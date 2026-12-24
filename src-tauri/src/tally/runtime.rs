use super::TallyProbeResult;
use super::{TallyClient, TallyCompany, TallyConfig, TallyLedger, VerifiedCompanyIdentity};
use crate::endpoint_wire::WireGateConfig;
use crate::reports::party_ledger_master::{BalanceDateBasis, PartyLedgerMasterSource};
use crate::tally::connection::canonical_loopback_origin;
use crate::tally::connection::{
    ComplianceRead, ComplianceScope, LedgerReadRequest, LedgerRequestFailed, NativePairedRead,
    PairedReadValidationError,
};
use crate::tally::connector::SealedReadRequest;
use crate::tally::runtime_control::{
    CircuitRejectReason, EndpointCircuitState, EndpointIdentity, EndpointRuntimeSnapshot,
    PortableReadRuntime, ReadAttempt, ReadExecutionError, ReadFailureClass, ReadRetryPolicy,
};
use crate::warning_codes::WarningCode;
use bridge_tally_core::{DateSpan, ExactDecimal, TallyDate};
use bridge_tally_protocol::native_outstandings::{
    compute_native_outstandings_with_exclusions, parse_company_currency,
    parse_company_currency_name, parse_currency_master_list, parse_native_bill_rows_unadmitted,
    parse_native_group_snapshot, parse_native_ledger_snapshot_classified,
    render_company_base_currency_request, render_company_currency_request,
    render_company_currency_request_with_originalname, render_native_bills_request,
    render_native_group_snapshot_request, render_native_ledger_export_request,
    render_native_ledger_snapshot_request, AgeingAnchor as NativeAgeingAnchor, BaseCurrencyName,
    ClassifiedLedgerSnapshot, CompanyCurrency, CurrencyMasters, ForeignCurrencyLedger,
    IdentifiedBaseCurrency, LedgerCurrencyRefusal, ListedCurrency, NativeBillsReportKind,
    NativeGroupSnapshot, NativeLedgerExportPeriod, NativeLedgerExportPeriodError,
    NativeLedgerSnapshotPeriod, NativeMasterSnapshot, NativeOutstandingsError,
    NativeOverdueCrosscheck,
};
use bridge_tally_protocol::outstandings_shared::{
    CompanyBookExtent, DateBoundaryProfile, OutstandingsReport,
};
use bridge_tally_protocol::{
    parse_companies_from_collection, parse_native_ledger_source_records_with_evidence,
    xml_read_profiles::ReadOnlyProfile,
};
use bridge_tally_transport::{TallyTransportError, WireWaitBudget};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

const MAX_ENDPOINT_SESSIONS: usize = 32;

#[path = "runtime_masters.rs"]
mod masters;
#[cfg(test)]
pub(crate) use masters::StockItemCountMismatch;
pub(crate) use masters::{
    sized_before_the_read, target_binding_mark, AdmittedCandidateRead, AdmittedStockGroups,
    AdmittedStockUnits, CompanyMarksParser, CompanyMasterMark, MastersKind, MastersReadError,
    MastersRows, StockItemReadKind, StockItemRecheckReads, VoucherNumberingRead,
};

#[cfg(test)]
#[path = "runtime_masters_tests.rs"]
mod masters_tests;

#[path = "runtime_company_features.rs"]
mod company_features;
pub(crate) use company_features::CompanyFeaturesReadError;

#[cfg(test)]
#[path = "runtime_company_features_tests.rs"]
mod company_features_tests;

#[path = "runtime_month_register.rs"]
mod month_register;
pub(crate) use month_register::MonthRegisterReadError;

#[path = "runtime_negative_ledgers.rs"]
mod negative_ledgers;
pub(crate) use negative_ledgers::NegativeLedgersReadError;
#[path = "runtime_party_bills.rs"]
mod party_bills;
pub(crate) use party_bills::{OpenBillsParty, PartyBillsReadError};

#[path = "runtime_stock_summary.rs"]
mod stock_summary;
pub(crate) use stock_summary::StockSummaryReadError;

#[cfg(test)]
#[path = "runtime_stock_summary_tests.rs"]
mod stock_summary_tests;

#[path = "runtime_stock_by_batch.rs"]
mod stock_by_batch;
#[cfg(test)]
pub(crate) use stock_by_batch::STOCK_QUERY_ANSWER_MAX_BYTES;
pub(crate) use stock_by_batch::{StockByBatchItem, StockByBatchRead, StockByBatchReadError};

#[cfg(test)]
#[path = "runtime_stock_by_batch_tests.rs"]
mod stock_by_batch_tests;

#[path = "runtime_negative_stock.rs"]
mod negative_stock;
pub(crate) use negative_stock::{NegativeStockAnswer, NegativeStockReadError};

#[path = "runtime_stock_by_godown.rs"]
mod stock_by_godown;
pub(crate) use stock_by_godown::{StockByGodownRead, StockByGodownReadError};

#[path = "runtime_trial_balance.rs"]
mod trial_balance;
pub(crate) use trial_balance::SingleCurrencyTrialBalance;
pub(crate) use trial_balance::{
    base_currency_ledgers_only_label, TrialBalanceCurrencyScope, TrialBalanceReadError,
    BASE_CURRENCY_LEDGERS_ONLY_LIMITATION,
};
pub use trial_balance::{TrialBalanceLedgerScope, TrialBalancePeriod, TrialBalanceRead};

#[cfg(test)]
#[path = "runtime_trial_balance_tests.rs"]
mod trial_balance_tests;

/// A company-list response bound to the exact transport bytes that produced
/// it. The MCP adapter uses this rather than reserializing parsed companies.
#[derive(Debug, Clone)]
pub struct AgentCompanyList {
    pub companies: Vec<TallyCompany>,
    pub response_bytes: usize,
    pub response_sha256: String,
}

/// A custom agent read bound to the stable paired transport response that
/// produced it. The decoded body is only for parsing; evidence remains tied to
/// the original encoded wire bytes.
#[derive(Debug, Clone)]
pub struct AgentRead {
    pub body: String,
    pub encoded_bytes: usize,
    pub encoded_sha256: String,
    /// The stricter of the date-boundary profiles the read's opening and
    /// closing identity brackets observed: Education if either reported it.
    pub boundary_profile: DateBoundaryProfile,
    /// The Tally both brackets saw: its release and licence tier, or nothing
    /// known when they differ.
    pub observed_tally: ObservedTally,
}

/// What an identity bracket's company list said of the Tally that answered:
/// its product, its release and its licence tier (Silver or Gold, none in
/// Education). A field is `None` when the capability answer did not give it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObservedTally {
    pub product: Option<String>,
    pub release: Option<String>,
    pub license_tier: Option<bridge_tally_core::LicenseTier>,
    pub education: bool,
}

impl ObservedTally {
    /// What a `CompanyListV2` answer says of the Tally that answered: by the
    /// full capability observation, and Education also by any `EDUMODE` field
    /// saying anything but `No` when that observation does not parse.
    pub(crate) fn of_company_list(xml: &str) -> Self {
        let observation =
            bridge_tally_protocol::parse_company_gateway_capability_observation(xml).ok();
        let education = observation
            .as_ref()
            .is_some_and(|observation| observation.educational_mode)
            || bridge_tally_protocol::company_list_may_be_in_educational_mode(xml);
        observation.map_or(
            Self {
                education,
                ..Self::default()
            },
            |observation| Self {
                product: Some(observation.product),
                release: observation.release,
                license_tier: match (education, observation.silver, observation.gold) {
                    (false, true, false) => Some(bridge_tally_core::LicenseTier::Silver),
                    (false, false, true) => Some(bridge_tally_core::LicenseTier::Gold),
                    _ => None,
                },
                education,
            },
        )
    }

    /// The Tally a paired read was served by: what both of its identity
    /// brackets said, or nothing known when they differ.
    pub(crate) fn agreed(opening: Self, closing: Self) -> Self {
        if opening == closing {
            opening
        } else {
            Self::default()
        }
    }
}

/// What the endpoint queue read to admit a post, before the aim: the reads of
/// the request's own kind.
enum QueuedReads<'a> {
    Vouchers {
        catalogue: String,
        groups: Option<String>,
        currencies: String,
        /// An invoice's masters, read again for the admission's judge (#1337).
        invoice_answers: Option<Box<super::approved_import::InvoiceAnswers>>,
    },
    Masters {
        /// The ledger admission the index reads were made for.
        admission: &'a super::approved_import::LedgerAdmission,
        ledgers_first: String,
        ledgers_second: String,
        groups_first: String,
        groups_second: String,
    },
    /// The candidate, stock-group and unit reads, each sized at the target's
    /// binding mark. Boxed: they carry the company three times.
    StockItem {
        admission: &'a super::approved_import::StockItemAdmission,
        reads: Box<(
            AdmittedCandidateRead,
            AdmittedStockGroups,
            AdmittedStockUnits,
        )>,
    },
}

async fn fetch_admitted_agent_read(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
    request: super::agent_read_request::AgentReadRequest,
) -> anyhow::Result<(AgentRead, RuntimeReadEvidence)> {
    let (opening, opening_tally) =
        bracket_verified_company_identity_observing_mode(client, identity).await?;
    if !request.window_accepted_by(opening) {
        return Err(EducationBoundaryRefusal.into());
    }
    let request_xml = request.clone().into_xml();
    let (body, encoded_bytes, encoded_sha256) = client
        .fetch_native_report_paired_with_evidence(request_xml.clone())
        .await?;
    let evidence = RuntimeReadEvidence::paired(&request_xml, encoded_sha256.clone(), encoded_bytes);
    let (closing, closing_tally) =
        bracket_verified_company_identity_observing_mode(client, identity)
            .await
            .map_err(|error| with_read_evidence(error, evidence.clone()))?;
    // Education reported only after the read may have served it: which mode
    // answered is unknown, so the read is refused as if it had been sent in
    // Education (a licence server dropping out mid-read does this).
    if !request.window_accepted_by(closing) {
        return Err(with_read_evidence(
            EducationBoundaryRefusal.into(),
            evidence.clone(),
        ));
    }
    let profile = if closing == DateBoundaryProfile::EducationRestricted {
        closing
    } else {
        opening
    };
    Ok((
        AgentRead {
            body,
            encoded_bytes,
            encoded_sha256,
            boundary_profile: profile,
            observed_tally: ObservedTally::agreed(opening_tally, closing_tally),
        },
        evidence,
    ))
}

/// The per-HTTP-request deadline an audit_read part's requests get. It is the
/// transport's own session deadline, not a longer one: owner ruling 2
/// (`docs/tally/UNIT_A_RULING_2.md`) denied raising the 20-second deadline, and
/// the audit-read design's 90 s would reverse that ruling, so it waits for the
/// owner. Nothing here enforces it; the session transport policy does, and a
/// test keeps the two equal.
///
/// It bounds each request, not the part: a single part sends three requests
/// (bracket, data, bracket) and a paired part six, so a part can take several
/// times this long.
///
/// What keeping it costs, measured on licensed books: a stock master read of
/// 43.4 s, a narrow voucher window of 42.8 s and a one-day voucher read of
/// 31-34 s all exceed it. Each is refused as `audit_part_deadline_exceeded`
/// rather than admitted late, so the planner must divide voucher windows
/// smaller than one day's AlterIDs, and a master read that slow cannot be
/// taken at all until the owner rules.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read by the audit_read planner, plan step 7; pinned here by its test"
    )
)]
pub(crate) const AUDIT_PART_DEADLINE: std::time::Duration =
    bridge_tally_transport::DEFAULT_REQUEST_TIMEOUT;

/// How an audit_read part is read. Voucher parts are read once; masters are
/// read twice and admitted only when the two responses match byte for byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the audit_read orchestrator, plan step 7")
)]
pub(crate) enum AuditPartShape {
    Single,
    Paired,
}

/// One admitted audit_read part: the HTTP response entity exactly as the
/// transport received it (after chunked framing is removed; content encodings
/// other than identity are refused), read between two identity brackets that
/// both matched, with an export status of success.
///
/// What the brackets prove is narrow: at each, the company list held exactly
/// one company with the complete identity tuple. They say nothing about the
/// state of the book between them, which another user may change; a caller
/// that needs a book-state witness brackets the part with the company's
/// AlterID marks itself.
#[derive(Debug, Clone)]
pub(crate) struct AuditPart {
    pub(crate) encoded_body: Vec<u8>,
    pub(crate) encoded_sha256: String,
    /// The decoded text, for admission only. What is sealed is `encoded_body`.
    pub(crate) body: String,
    /// Time spent on the data request or requests, excluding the brackets.
    pub(crate) elapsed: std::time::Duration,
    pub(crate) evidence: RuntimeReadEvidence,
    /// The stricter of the date-boundary profiles the two brackets observed:
    /// Education if either reported it.
    pub(crate) boundary_profile: DateBoundaryProfile,
}

/// Why a part was not admitted. No failure carries a body: a part is admitted
/// whole or not at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuditPartFailureKind {
    /// The request did not name exactly the verified company. Nothing was sent.
    RequestNotCompanyScoped,
    Deadline,
    SizeLimit,
    /// The request reached Tally and the connection ended before a complete
    /// response.
    ConnectionDropped,
    /// Tally's response was refused at its head (HTTP status, content type or
    /// content encoding), usually abandoning the body unread, or because a
    /// complete body could not be decoded.
    HeadRejected(&'static str),
    /// The read was cancelled. If it had started, Tally may still be working.
    Cancelled,
    /// Nothing reached Tally.
    Unreachable,
    /// The runtime's queue or circuit breaker refused before sending anything.
    NotSent(&'static str),
    /// The two reads of a paired part differed: the book changed between them.
    PairDrift,
    /// The company was absent, ambiguous or changed at a bracket.
    IdentityChanged,
    /// Education mode was observed and would not honour this part's
    /// `SVFROMDATE`/`SVTODATE`: it answers such a window with a well-formed
    /// empty collection (bridge#581). Refused before sending when the opening
    /// bracket reports it, and after the read, discarding the body, when only
    /// the closing bracket does.
    EducationBoundary,
    /// A complete response whose export status was not success, such as an
    /// error envelope for a company Tally could not select.
    ResponseRejected,
    /// Any other refusal, by its existing safe code.
    Other(&'static str),
}

impl AuditPartFailureKind {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::RequestNotCompanyScoped => "audit_part_request_not_company_scoped",
            Self::Deadline => "audit_part_deadline_exceeded",
            Self::SizeLimit => "audit_part_response_size_limit_exceeded",
            Self::ConnectionDropped => "audit_part_connection_dropped",
            Self::HeadRejected(_) => "audit_part_response_head_rejected",
            Self::Cancelled => "audit_part_cancelled",
            Self::Unreachable => "audit_part_endpoint_unreachable",
            Self::NotSent(code) | Self::Other(code) => code,
            Self::PairDrift => "audit_part_pair_drift",
            Self::IdentityChanged => "audit_part_company_identity_changed",
            Self::EducationBoundary => "audit_part_window_unsupported_in_education",
            Self::ResponseRejected => "audit_part_response_rejected",
        }
    }

    /// Whether the same request may be sent again later as it stands. A size
    /// refusal is not: the plan must divide the part. An identity change is
    /// not: the read must start again from the company list. A pair drift is,
    /// but a caller must cap how often, because a responder whose output is
    /// not deterministic drifts every time.
    pub(crate) const fn retryable(self) -> bool {
        matches!(
            self,
            Self::Deadline
                | Self::ConnectionDropped
                | Self::Cancelled
                | Self::Unreachable
                | Self::NotSent(_)
                | Self::PairDrift
        )
    }
}

#[derive(Debug)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the audit_read orchestrator, plan step 7")
)]
pub(crate) struct AuditPartFailure {
    pub(crate) kind: AuditPartFailureKind,
    /// Completed source bodies read before the refusal, if any.
    pub(crate) evidence: Option<RuntimeReadEvidence>,
}

impl AuditPartFailure {
    fn new(kind: AuditPartFailureKind) -> Self {
        Self {
            kind,
            evidence: None,
        }
    }
}

/// A complete response whose export status was not success.
#[derive(Debug, thiserror::Error)]
#[error("audit_part_response_rejected")]
struct AuditResponseRejected;

/// Whether `request` names exactly one `SVCURRENTCOMPANY`, in
/// `ENVELOPE/BODY/DESC/STATICVARIABLES` where Tally reads it, equal to the
/// verified company's name. Without one there, Tally reads whichever company
/// is active; with a different one, it reads that company. An element of that
/// name anywhere else is refused too, rather than trusted to be inert.
fn request_scopes_company(request: &str, company: &str) -> bool {
    use quick_xml::events::Event;
    const STATIC_VARIABLES: [&[u8]; 4] = [b"ENVELOPE", b"BODY", b"DESC", b"STATICVARIABLES"];
    let mut reader = quick_xml::Reader::from_str(request);
    let mut path = Vec::<Vec<u8>>::new();
    let mut named = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                let name = element.name().as_ref().as_bytes().to_ascii_uppercase();
                if name == b"SVCURRENTCOMPANY" {
                    let anchored = path.len() == STATIC_VARIABLES.len()
                        && path
                            .iter()
                            .zip(STATIC_VARIABLES)
                            .all(|(part, expected)| part.as_slice() == expected);
                    if !anchored {
                        return false;
                    }
                    let Ok(text) = reader.read_text(element.name()) else {
                        return false;
                    };
                    let Ok(text) = quick_xml::escape::unescape(&text) else {
                        return false;
                    };
                    named.push(text.into_owned());
                } else {
                    path.push(name);
                }
            }
            Ok(Event::Empty(element))
                if element
                    .name()
                    .as_ref()
                    .eq_ignore_ascii_case("SVCURRENTCOMPANY") =>
            {
                return false;
            }
            Ok(Event::End(_)) => {
                path.pop();
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    matches!(named.as_slice(), [only] if only == company)
}

fn classify_audit_part_failure(error: &anyhow::Error) -> AuditPartFailure {
    let kind = if error
        .chain()
        .any(|cause| cause.is::<EducationBoundaryRefusal>())
    {
        AuditPartFailureKind::EducationBoundary
    } else if error.chain().any(|cause| cause.is::<ToolCancelled>()) {
        // Withdrawn before the operation was queued: nothing was sent.
        AuditPartFailureKind::NotSent("request_cancelled")
    } else if let Some(transport) = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<TallyTransportError>())
    {
        match transport {
            TallyTransportError::RequestTimedOut => AuditPartFailureKind::Deadline,
            TallyTransportError::ResponseTooLarge { .. } => AuditPartFailureKind::SizeLimit,
            TallyTransportError::RequestFailed
            | TallyTransportError::ResponseReadFailed
            | TallyTransportError::ResponseTruncated => AuditPartFailureKind::ConnectionDropped,
            TallyTransportError::HttpStatus { .. }
            | TallyTransportError::InvalidEncoding { .. }
            | TallyTransportError::EmptyAnswer
            | TallyTransportError::UnsupportedContentEncoding => {
                AuditPartFailureKind::HeadRejected(transport.safe_code())
            }
            TallyTransportError::ConnectionFailed => AuditPartFailureKind::Unreachable,
            // Held back by the endpoint's wire gate (#697): nothing was sent.
            TallyTransportError::WireRefused { refusal } => {
                AuditPartFailureKind::NotSent(refusal.safe_code())
            }
            other => AuditPartFailureKind::Other(other.safe_code()),
        }
    } else if error
        .chain()
        .any(|cause| cause.is::<crate::tally::connection::NativeReportPairDrift>())
    {
        AuditPartFailureKind::PairDrift
    } else if error
        .chain()
        .any(|cause| cause.is::<CompanyIdentityBracketError>())
    {
        AuditPartFailureKind::IdentityChanged
    } else if error
        .chain()
        .any(|cause| cause.is::<AuditResponseRejected>())
    {
        AuditPartFailureKind::ResponseRejected
    } else if let Some(control) = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<TallyRuntimeControlError>())
    {
        match control {
            TallyRuntimeControlError::Cancelled => AuditPartFailureKind::Cancelled,
            TallyRuntimeControlError::QueueDeadline => {
                AuditPartFailureKind::NotSent("endpoint_queue_deadline_exceeded")
            }
            TallyRuntimeControlError::CircuitCooldown => {
                AuditPartFailureKind::NotSent("endpoint_circuit_cooldown")
            }
            TallyRuntimeControlError::HalfOpenProbeInFlight => {
                AuditPartFailureKind::NotSent("endpoint_half_open_probe_in_flight")
            }
            TallyRuntimeControlError::EndpointSessionCapacity => {
                AuditPartFailureKind::NotSent("endpoint_session_capacity_reached")
            }
        }
    } else {
        AuditPartFailureKind::Other("audit_part_read_failed")
    };
    AuditPartFailure {
        kind,
        evidence: error
            .chain()
            .find_map(|cause| cause.downcast_ref::<RuntimeReadFailure>())
            .map(|failure| failure.evidence.clone()),
    }
}

async fn fetch_admitted_audit_part(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
    request: super::agent_read_request::AgentReadRequest,
    shape: AuditPartShape,
) -> anyhow::Result<AuditPart> {
    // As for every admitted agent read (bridge#581): the mode comes from the
    // bracket's own company list, and a window Education would serve empty is
    // refused before it is sent.
    let (opening, _) = bracket_verified_company_identity_observing_mode(client, identity).await?;
    if !request.window_accepted_by(opening) {
        return Err(EducationBoundaryRefusal.into());
    }
    let window = request.clone();
    let request_xml = request.into_xml();
    let started = Instant::now();
    let raw = match shape {
        AuditPartShape::Single => client.post_xml_raw(request_xml.clone()).await?,
        AuditPartShape::Paired => client.post_xml_raw_paired(request_xml.clone()).await?,
    };
    let elapsed = started.elapsed();
    let evidence = match shape {
        AuditPartShape::Single => RuntimeReadEvidence::single(
            &request_xml,
            raw.encoded_sha256.clone(),
            raw.encoded_body.len(),
        ),
        AuditPartShape::Paired => RuntimeReadEvidence::paired(
            &request_xml,
            raw.encoded_sha256.clone(),
            raw.encoded_body.len(),
        ),
    };
    // The same envelope check for every answer. The company Object export's
    // header also carries five product release fields (item 697-S0A), which are
    // set aside first; everything else about its envelope is still checked. The
    // company part's own admission (`admit_audit_company_part`) then checks it
    // again, as the audit read does on the body.
    let envelope = if window.is_company_object() {
        without_release_header(&raw.text)
    } else {
        std::borrow::Cow::Borrowed(raw.text.as_str())
    };
    if !matches!(
        bridge_tally_protocol::export_status(&envelope),
        Ok(bridge_tally_protocol::TallyExportStatus::Success)
    ) {
        return Err(with_read_evidence(
            AuditResponseRejected.into(),
            evidence.clone(),
        ));
    }
    let (closing, _) = bracket_verified_company_identity_observing_mode(client, identity)
        .await
        .map_err(|error| with_read_evidence(error, evidence.clone()))?;
    // Education reported only after the part may have been served by it: which
    // mode answered is unknown, so the part is refused as if sent in Education.
    if !window.window_accepted_by(closing) {
        return Err(with_read_evidence(
            EducationBoundaryRefusal.into(),
            evidence.clone(),
        ));
    }
    let boundary_profile = if closing == DateBoundaryProfile::EducationRestricted {
        closing
    } else {
        opening
    };
    Ok(AuditPart {
        encoded_body: raw.encoded_body,
        encoded_sha256: raw.encoded_sha256,
        body: raw.text,
        elapsed,
        evidence,
        boundary_profile,
    })
}

/// The company Object export's answer with its five product release fields
/// (`PRODMAJORVER`, `PRODMINORVER`, `PRODMAJORREL`, `PRODMINORREL`, `PRODTYPE`) taken out of
/// the `HEADER`, each at most once and only when its value is a number. A repeated field,
/// a value that is not a number and any other header field stay, so the envelope check
/// refuses them.
fn without_release_header(text: &str) -> std::borrow::Cow<'_, str> {
    const FIELDS: [&str; 5] = [
        "PRODMAJORVER",
        "PRODMINORVER",
        "PRODMAJORREL",
        "PRODMINORREL",
        "PRODTYPE",
    ];
    let Some(start) = text.find("<HEADER>") else {
        return std::borrow::Cow::Borrowed(text);
    };
    let Some(length) = text[start..].find("</HEADER>") else {
        return std::borrow::Cow::Borrowed(text);
    };
    let end = start + length;
    let mut header = text[start..end].to_string();
    for field in FIELDS {
        let (open, close) = (format!("<{field}>"), format!("</{field}>"));
        let Some(at) = header.find(&open) else {
            continue;
        };
        let value_start = at + open.len();
        let Some(value_length) = header[value_start..].find(&close) else {
            continue;
        };
        let value = &header[value_start..value_start + value_length];
        if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
            header.replace_range(at..value_start + value_length + close.len(), "");
        }
    }
    std::borrow::Cow::Owned(format!("{}{}{}", &text[..start], header, &text[end..]))
}

/// An approved import response retains the import wire separately from the
/// source observations that admitted it. The ledger's request/response hashes
/// must remain the raw import bytes, not a composite admission digest.
#[derive(Debug, Clone)]
pub(crate) struct ApprovedImportDispatch {
    pub(crate) body: String,
    pub(crate) response_evidence: RuntimeReadEvidence,
    pub(crate) admission_evidence: RuntimeReadEvidence,
    /// Every loaded company's change marks, read last before the POST (#574).
    pub(crate) company_marks_before: String,
}

/// Commitments to completed runtime source observations, using actual encoded
/// request and response bodies. Stable pairs share a hash and count both bodies;
/// a failed pair may retain only its first body, or combine differing bodies.
/// Auxiliary health and identity guards are not native-report source bodies.
/// Retried operations retain their terminal attempt only, not total traffic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeReadEvidence {
    pub request_sha256: String,
    pub response_sha256: String,
    pub bytes: usize,
}

tokio::task_local! {
    /// The cancellation of the one agent tool call running in this task, when
    /// its caller can withdraw it (an MCP `notifications/cancelled`, or the host
    /// closing its input). Checked before each queued operation starts. Within
    /// an operation it is checked only by the queued post's reads before its
    /// intent (#778), and only before each request starts: a request already
    /// sent to Tally runs to completion, since abandoning a request does not
    /// stop Tally (protocol reference §11b.2).
    pub(crate) static TOOL_CANCELLATION: CancellationToken;
}

tokio::task_local! {
    /// One user-level operation's wait for the endpoint wire lock (#697 item
    /// (a)): one MCP tool call, or a desktop command that scopes it (the ones
    /// in `commands.rs` that call `with_operation_wire_budget`), whose host
    /// gives up after about 60 s. Every runtime operation run in this task
    /// draws on the one budget the first of them creates, so the call waits at
    /// most `WireRetryPolicy::total` in all, however many runtime operations
    /// it makes. A task without it (a spawned snapshot run, a test, and the
    /// desktop commands that do not scope it) gives each runtime operation a
    /// budget of its own: still bounded, never unbounded, but not one budget
    /// for the whole command.
    static OPERATION_WIRE_BUDGET: std::sync::OnceLock<WireWaitBudget>;
}

/// Run `operation`, one MCP tool call or one desktop command, under one wire
/// lock wait budget shared by every runtime operation it makes in this task.
///
/// The operation is boxed: a tool call's state machine is large, and scoped
/// inline it grew the MCP loop's future past a 2 MiB test thread's stack (and
/// would past Windows' 1 MiB main thread's; see `run_post`).
pub(crate) async fn with_operation_wire_budget<F: Future>(operation: F) -> F::Output {
    OPERATION_WIRE_BUDGET
        .scope(std::sync::OnceLock::new(), Box::pin(operation))
        .await
}

/// As [`with_operation_wire_budget`], with the shared wait budget already
/// set to `total` (capped at `WIRE_WAIT_MAX`) rather than the policy's own.
pub(crate) async fn with_operation_wire_budget_of<F: Future>(
    total: std::time::Duration,
    operation: F,
) -> F::Output {
    let budget = std::sync::OnceLock::new();
    let _ = budget.set(WireWaitBudget::new(total));
    OPERATION_WIRE_BUDGET
        .scope(budget, Box::pin(operation))
        .await
}

/// What the enclosing operation's shared wire-wait budget has left, or `None`
/// when no runtime operation of it has drawn on one yet, so the next would
/// start a fresh one at the policy's total (#893).
pub(crate) fn operation_wire_budget_remaining() -> Option<std::time::Duration> {
    OPERATION_WIRE_BUDGET
        .try_with(|shared| shared.get().map(WireWaitBudget::remaining))
        .ok()
        .flatten()
}

/// A failed pre-intent read as the typed admission refusal, with the transport
/// failure as context (a context value is not reachable by `downcast_ref`). A
/// wire refusal stays the error itself: it says the port was busy, with a
/// retry time, and nothing was sent. So does a send the call withdrew before
/// it started (#778): it names the withdrawal, and nothing was sent.
fn unconfirmed_unless_wire_refused(
    error: anyhow::Error,
    unconfirmed: super::approved_import::ApprovedImportAdmissionError,
) -> anyhow::Error {
    let withdrawn = error.chain().any(|cause| {
        cause.downcast_ref::<TallyTransportError>() == Some(&TallyTransportError::SendWithdrawn)
    });
    if withdrawn || crate::endpoint_wire::wire_refusal(&error).is_some() {
        return error;
    }
    anyhow::Error::new(unconfirmed).context(format!("{error:#}"))
}

/// The tool call was withdrawn before this operation started; nothing was sent.
#[derive(Debug, thiserror::Error)]
#[error("request_cancelled")]
pub(crate) struct ToolCancelled;

/// A post of Tally's Bills Receivable or Payable report cut at the request
/// limit (#2119), as a cause of its own. The outstandings read's other
/// requests are cut at the same limit with only the transport's reason, so a
/// next step written for the Bills report names no other read.
///
/// Transparent, as `PairedNativeReportResponseFailure` is: the message is the
/// wrapped error's and the source is its head, so the transport error stays in
/// the chain and how the failure classifies does not change.
#[derive(Debug)]
pub(crate) struct BillsReportDeadlineExceeded(anyhow::Error);

impl BillsReportDeadlineExceeded {
    pub(crate) const SAFE_CODE: &'static str = "native_bills_report_deadline_exceeded";
}

impl std::fmt::Display for BillsReportDeadlineExceeded {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}

impl std::error::Error for BillsReportDeadlineExceeded {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

/// A Bills report read's failure, marked [`BillsReportDeadlineExceeded`] when
/// one of its two posts was cut at the request limit. A health check between
/// or after them is not the report's request and is not marked. The mark goes
/// under the read's evidence, so a body read before the cut stays accounted.
pub(crate) fn mark_bills_report_deadline(error: anyhow::Error) -> anyhow::Error {
    let cut = error
        .chain()
        .filter_map(|cause| {
            cause.downcast_ref::<crate::tally::connection::PairedNativeReportResponseFailure>()
        })
        .any(|post| post.transport_error() == Some(&TallyTransportError::RequestTimedOut));
    if !cut {
        return error;
    }
    match error.downcast::<RuntimeReadFailure>() {
        Ok(RuntimeReadFailure { evidence, source }) => RuntimeReadFailure {
            evidence,
            source: anyhow::Error::new(BillsReportDeadlineExceeded(source)),
        }
        .into(),
        Err(error) => anyhow::Error::new(BillsReportDeadlineExceeded(error)),
    }
}

/// Retains admitted source commitments when a runtime read cannot be released.
#[derive(Debug, thiserror::Error)]
#[error("{source}")]
pub(crate) struct RuntimeReadFailure {
    pub(crate) evidence: RuntimeReadEvidence,
    #[source]
    source: anyhow::Error,
}

/// The request of the party ledger read that failed (#2265). Context is found by downcast from
/// the error it wraps, and not from a concrete error around it, so each `RuntimeReadFailure` in
/// the chain is opened.
pub(crate) fn failed_ledger_request(error: &anyhow::Error) -> Option<LedgerReadRequest> {
    error
        .chain()
        .filter_map(|cause| cause.downcast_ref::<RuntimeReadFailure>())
        .find_map(|failure| failure.source.downcast_ref::<LedgerRequestFailed>())
        .map(|failed| failed.request)
}

pub(crate) fn with_read_evidence(
    source: anyhow::Error,
    prior: RuntimeReadEvidence,
) -> anyhow::Error {
    let evidence = match source.downcast_ref::<RuntimeReadFailure>() {
        Some(failure) => prior.combine(failure.evidence.clone()),
        None => prior,
    };
    RuntimeReadFailure { evidence, source }.into()
}

impl RuntimeReadEvidence {
    pub(crate) fn empty() -> Self {
        Self {
            request_sha256: String::new(),
            response_sha256: String::new(),
            bytes: 0,
        }
    }

    pub(crate) fn paired(request: &str, response_sha256: String, encoded_bytes: usize) -> Self {
        // Stable pairs share one commitment and count both completed bodies.
        Self::single(request, response_sha256, encoded_bytes.saturating_mul(2))
    }

    pub(crate) fn single(request: &str, response_sha256: String, encoded_bytes: usize) -> Self {
        Self {
            request_sha256: sha256_hex(&bridge_tally_protocol::encode_tally_xml_request_utf16le(
                request,
            )),
            response_sha256,
            bytes: encoded_bytes,
        }
    }

    pub(crate) fn combine(self, other: Self) -> Self {
        if self.request_sha256.is_empty() && self.response_sha256.is_empty() {
            return other;
        }
        if other.request_sha256.is_empty() && other.response_sha256.is_empty() {
            return self;
        }
        Self {
            request_sha256: sha256_hex(
                format!("{}:{}", self.request_sha256, other.request_sha256).as_bytes(),
            ),
            response_sha256: sha256_hex(
                format!("{}:{}", self.response_sha256, other.response_sha256).as_bytes(),
            ),
            bytes: self.bytes.saturating_add(other.bytes),
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn agent_company_list_from_response(
    response: String,
    encoded_bytes: usize,
    encoded_sha256: String,
) -> anyhow::Result<AgentCompanyList> {
    let companies = parse_companies_from_collection(&response)?;
    Ok(AgentCompanyList {
        response_bytes: encoded_bytes,
        response_sha256: encoded_sha256,
        companies,
    })
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum CompanyIdentityBracketError {
    #[error(
        "Tally returned a presentation-equivalent same-GUID company with a distinct book tuple"
    )]
    PresentationCollision,
    #[error("Tally complete company identity was absent or ambiguous")]
    AbsentOrAmbiguous,
}

impl CompanyIdentityBracketError {
    /// The cause a refused read names; it holds no data (#1699).
    pub(crate) const fn safe_code(&self) -> &'static str {
        match self {
            Self::PresentationCollision => "company_identity_presentation_collision",
            Self::AbsentOrAmbiguous => "company_identity_absent_or_ambiguous",
        }
    }
}

/// The company-identity cause of one error in a chain, if it is one of the two identity checks:
/// the bracket around a scoped read, or the outstandings parse that found another company's
/// identity in the answer (#1699). Every other error is `None`, so a caller falls back to its own
/// code. The cause carries no company name or other data.
pub(crate) fn company_identity_cause(
    cause: &(dyn std::error::Error + 'static),
) -> Option<&'static str> {
    if let Some(bracket) = cause.downcast_ref::<CompanyIdentityBracketError>() {
        return Some(bracket.safe_code());
    }
    matches!(
        cause.downcast_ref::<bridge_tally_protocol::outstandings_shared::OutstandingsError>(),
        Some(
            bridge_tally_protocol::outstandings_shared::OutstandingsError::CompanyIdentityMismatch
        )
    )
    .then_some("company_identity_not_matched")
}

/// The first company-identity cause in a refused read's error chain.
pub(crate) fn company_identity_refusal_cause(error: &anyhow::Error) -> Option<&'static str> {
    error.chain().find_map(company_identity_cause)
}

/// Re-enumerate the complete identity immediately before or after a scoped
/// read. Tally accepts a company name as the scope selector, so the GUID alone
/// is not a sufficient witness when company names differ only by presentation.
/// The company's Currency masters, and its base among them when Tally
/// identifies one (bridge#551): the plain read, and, only for a book with
/// several masters, the `ORIGINALNAME` re-read (which must return the same
/// masters) and the Company collection's `CURRENCYNAME`. Each read is paired.
/// The caller brackets it with the identity and extent reads. The masters
/// returned are the `ORIGINALNAME` re-read's when it was sent, else the plain
/// read's.
pub(crate) async fn read_classified_currency(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
    evidence: &mut RuntimeReadEvidence,
) -> anyhow::Result<(
    CurrencyMasters,
    Option<bridge_tally_protocol::native_outstandings::IdentifiedBaseCurrency>,
)> {
    let paired_read = |request: String, stability| async move {
        let body = client.fetch_native_report_paired(request.clone()).await?;
        let (body, encoded_bytes, encoded_sha256) = body.require_stable(stability)?;
        anyhow::Ok((
            body,
            RuntimeReadEvidence::paired(&request, encoded_sha256, encoded_bytes),
        ))
    };
    let (body, read) = paired_read(
        render_company_currency_request(identity.company_name()),
        PairedReadValidationError::CurrencyMaster,
    )
    .await?;
    *evidence = evidence.clone().combine(read);
    let masters = parse_currency_master_list(&body)?;
    if masters.count() > 1 {
        read_base_among_several(client, identity, evidence, masters).await
    } else {
        let identified = masters.identify_base(None);
        Ok((masters, identified))
    }
}

/// The base among a company's several Currency masters, when Tally identifies
/// one: the `ORIGINALNAME` re-read, which must return the same masters, and
/// the Company collection's `CURRENCYNAME` (bridge#551). Each read is paired.
pub(crate) async fn identify_base_among_several(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
    evidence: &mut RuntimeReadEvidence,
    masters: CurrencyMasters,
) -> anyhow::Result<Option<bridge_tally_protocol::native_outstandings::IdentifiedBaseCurrency>> {
    Ok(read_base_among_several(client, identity, evidence, masters)
        .await?
        .1)
}

/// As [`identify_base_among_several`], also returning the re-read masters,
/// which carry `ORIGINALNAME`.
async fn read_base_among_several(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
    evidence: &mut RuntimeReadEvidence,
    masters: CurrencyMasters,
) -> anyhow::Result<(
    CurrencyMasters,
    Option<bridge_tally_protocol::native_outstandings::IdentifiedBaseCurrency>,
)> {
    let paired_read = |request: String, stability| async move {
        let body = client.fetch_native_report_paired(request.clone()).await?;
        let (body, encoded_bytes, encoded_sha256) = body.require_stable(stability)?;
        anyhow::Ok((
            body,
            RuntimeReadEvidence::paired(&request, encoded_sha256, encoded_bytes),
        ))
    };
    let (with_original_names, company_currency_name) = {
        let (body, read) = paired_read(
            render_company_currency_request_with_originalname(identity.company_name()),
            PairedReadValidationError::CurrencyMaster,
        )
        .await?;
        *evidence = evidence.clone().combine(read);
        let with_original_names = parse_currency_master_list(&body)?;
        // The re-read must return the masters the plain read did; only then
        // does its ORIGINALNAME describe them.
        if !with_original_names.same_masters_as(&masters) {
            return Err(anyhow::Error::new(
                PairedReadValidationError::CurrencyMaster,
            ));
        }
        let (body, read) = paired_read(
            render_company_base_currency_request(identity.company_name()),
            PairedReadValidationError::CompanyCurrencyName,
        )
        .await?;
        *evidence = evidence.clone().combine(read);
        (
            with_original_names,
            parse_company_currency_name(&body, identity.company_guid())?,
        )
    };
    // The base is identified among the re-read masters, whose ORIGINALNAME the
    // company's CURRENCYNAME names.
    let identified = with_original_names.identify_base(Some(company_currency_name.as_str()));
    Ok((with_original_names, identified))
}

async fn bracket_verified_company_identity(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
) -> anyhow::Result<()> {
    let companies = client.fetch_companies().await?;
    admit_company_identity(&companies, identity)
}

/// As [`bracket_verified_company_identity`], also returning the date-boundary
/// profile the same company-list response reports. Education mode is read from
/// the `EDUMODE` field every `CompanyListV2` row carries, so observing it here
/// costs no request. Any `EDUMODE` field that does not say `No` is enough, even
/// when the other capability fields do not parse. A response with no `EDUMODE`
/// field at all keeps the mode-agnostic profile, as before bridge#581.
async fn bracket_verified_company_identity_observing_mode(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
) -> anyhow::Result<(DateBoundaryProfile, ObservedTally)> {
    let (companies, _, education, tally) =
        client.fetch_companies_observing_education_mode().await?;
    admit_company_identity(&companies, identity)?;
    let profile = if education {
        DateBoundaryProfile::EducationRestricted
    } else {
        DateBoundaryProfile::ModeAgnostic
    };
    Ok((profile, tally))
}

/// A read refused because Education mode would not honour its
/// `SVFROMDATE`/`SVTODATE` (the 1st, 2nd or 31st only). Education answers such
/// a read with a well-formed empty collection, not an error (bridge#581), so it
/// is refused before sending when the opening identity bracket reports
/// Education, and after the read, discarding it, when only the closing bracket
/// does. Raised by agent reads (reported as this code) and audit parts
/// (reported as `audit_part_window_unsupported_in_education`).
#[derive(Debug, thiserror::Error)]
#[error("window_part_boundary_unsupported_in_education")]
pub(crate) struct EducationBoundaryRefusal;

fn admit_company_identity(
    companies: &[TallyCompany],
    identity: &VerifiedCompanyIdentity,
) -> anyhow::Result<()> {
    if companies
        .iter()
        .any(|company| identity.is_presentation_equivalent_guid_sibling(company))
    {
        return Err(CompanyIdentityBracketError::PresentationCollision.into());
    }
    let matches = companies
        .iter()
        .filter(|company| identity.matches_observed_company(company))
        .count();
    if matches != 1 {
        return Err(CompanyIdentityBracketError::AbsentOrAmbiguous.into());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EndpointKey(String);

impl EndpointKey {
    pub fn from_config(config: &TallyConfig) -> anyhow::Result<Self> {
        Ok(Self(canonical_loopback_origin(config)?))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TallySessionSnapshot {
    pub session_id: String,
    pub canonical_endpoint: String,
    pub issued_requests: u64,
    pub active_requests: usize,
    pub active_request_ids: Vec<String>,
    pub consecutive_failures: u32,
    pub circuit_state: CircuitState,
    pub circuit_retry_after_unix_ms: Option<i64>,
    pub last_success_unix_ms: Option<i64>,
    pub last_failure_unix_ms: Option<i64>,
    pub cached_capability_observed_at_unix_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CircuitState {
    Closed,
    Open,
    HalfOpen,
}

/// A typed INR admission for a monetary document, constructed only after
/// Tally's own currency read establishes an INR base (bridge#551: no operator
/// assertion remains). No other currency can reach an INR formatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum OutstandingsCurrencyAssertion {
    #[serde(rename = "INR")]
    Inr,
}

/// An INR admission that is inseparable from the company extent observed
/// during the currency read. Party/ledger masters and the single-master
/// paths consume it; the outstandings reads wrap it in a classified witness
/// ([`ClassifiedCurrencyWitness`]).
#[derive(Debug, Clone)]
pub(crate) struct PartyLedgerMasterCurrencyAssertion {
    assertion: OutstandingsCurrencyAssertion,
    decimal_places: u8,
    currency_read_extent: CompanyBookExtent,
    /// The base Currency master's NAME, which each ledger's own
    /// `CURRENCYNAME` is compared with (bridge#551). `None` where no single
    /// master's NAME was read; every ledger then refuses as unmatched.
    base: Option<bridge_tally_protocol::native_outstandings::BaseCurrencyName>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PartyLedgerMasterCurrency {
    pub(crate) assertion: OutstandingsCurrencyAssertion,
    pub(crate) decimal_places: u8,
}

impl PartyLedgerMasterCurrencyAssertion {
    /// The base Currency master's NAME each ledger's own currency is compared
    /// with, where one was read.
    pub(crate) fn ledger_currency_base(
        &self,
    ) -> Option<&bridge_tally_protocol::native_outstandings::BaseCurrencyName> {
        self.base.as_ref()
    }

    /// Releases the INR assertion only when the monetary master read opens on
    /// the exact company extent that the existing currency probe observed.
    pub(crate) fn require_opening_extent(
        &self,
        opening_extent: &CompanyBookExtent,
    ) -> anyhow::Result<PartyLedgerMasterCurrency> {
        if self.currency_read_extent == *opening_extent {
            return Ok(PartyLedgerMasterCurrency {
                assertion: self.assertion,
                decimal_places: self.decimal_places,
            });
        }

        Err(anyhow::Error::new(
            PairedReadValidationError::CurrencyToMasterExtent,
        ))
    }
}

/// An INR admission whose base master was identified by the classified
/// currency read, possibly among several Currency masters (bridge#551). Only
/// the outstandings read accepts it, through [`OutstandingsCurrencyWitness`]:
/// a path that does not compare each ledger's own currency with the base would
/// sum a foreign ledger's plain amounts as rupees. Its fields are private to
/// this module and its test and child modules; only
/// [`ClassifiedCompanyCurrencyRead::admit_inr_classified`] builds one.
#[derive(Debug, Clone)]
pub(crate) struct ClassifiedCurrencyWitness(PartyLedgerMasterCurrencyAssertion, ClassifiedBase);

/// Proof that a result was read under a [`ClassifiedCurrencyWitness`], which
/// [`OutstandingsLoadResult::BaseCurrencyLedgersOnly`] and
/// [`OutstandingsLoadResult::WithheldWithLedgersSetAside`] must carry: only
/// `admit_inr_classified` mints one, so a single-master witness cannot
/// produce either result by construction.
/// A classified witness on a book with one master cannot either: its base
/// refuses a ledger in another currency in `classify_ledger_currencies`. Its
/// field is private to this module and its test and child modules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifiedBase(());

/// The currency witness an outstandings read runs under: a single master's
/// (`admit_inr`'s shape), or a classified base's.
#[derive(Debug, Clone)]
pub(crate) enum OutstandingsCurrencyWitness {
    SingleMaster(PartyLedgerMasterCurrencyAssertion),
    Classified(ClassifiedCurrencyWitness),
}

impl From<PartyLedgerMasterCurrencyAssertion> for OutstandingsCurrencyWitness {
    fn from(witness: PartyLedgerMasterCurrencyAssertion) -> Self {
        Self::SingleMaster(witness)
    }
}

impl From<ClassifiedCurrencyWitness> for OutstandingsCurrencyWitness {
    fn from(witness: ClassifiedCurrencyWitness) -> Self {
        Self::Classified(witness)
    }
}

impl ClassifiedCurrencyWitness {
    /// The assertion the compliance source reads under (bridge#551). That
    /// source compares every ledger's own currency with this base before it
    /// parses a balance, and leaves a foreign ledger out by name, so it is a
    /// path that does compare; see this type's doc.
    pub(crate) fn into_compliance_assertion(self) -> PartyLedgerMasterCurrencyAssertion {
        self.0
    }
}

impl OutstandingsCurrencyWitness {
    fn classified_base(&self) -> Option<ClassifiedBase> {
        match self {
            Self::SingleMaster(_) => None,
            Self::Classified(ClassifiedCurrencyWitness(_, base)) => Some(base.clone()),
        }
    }

    fn assertion(&self) -> &PartyLedgerMasterCurrencyAssertion {
        match self {
            Self::SingleMaster(witness)
            | Self::Classified(ClassifiedCurrencyWitness(witness, _)) => witness,
        }
    }
}

/// The classified currency read (bridge#551): the Currency masters with
/// `ORIGINALNAME` and, with several, the company's own `CURRENCYNAME`, which
/// identify the base master (TALLY_PROTOCOL_REFERENCE §9.10a.2).
#[derive(Debug, Clone)]
pub(crate) struct ClassifiedCompanyCurrencyRead {
    masters: CurrencyMasters,
    identified: Option<IdentifiedBaseCurrency>,
    extent: CompanyBookExtent,
    evidence: RuntimeReadEvidence,
}

impl ClassifiedCompanyCurrencyRead {
    pub(crate) fn evidence(&self) -> RuntimeReadEvidence {
        self.evidence.clone()
    }

    /// Every master the read returned, in read order, marking the identified
    /// base; refused if any text in them was lost or hides
    /// ([`CurrencyMasters::listing`]).
    pub(crate) fn listing(&self) -> Result<Vec<ListedCurrency>, NativeOutstandingsError> {
        self.masters.listing(self.identified.as_ref())
    }

    /// The identified base of an INR book, which a composite is read against (bridge#683).
    pub(crate) fn inr_base(self) -> Option<IdentifiedBaseCurrency> {
        self.identified.filter(IdentifiedBaseCurrency::is_inr)
    }

    /// INR for the identified base, by its mailing name; the codes are
    /// `admit_inr`'s.
    pub(crate) fn admit_inr_classified(self) -> Result<ClassifiedCurrencyWitness, &'static str> {
        if self.masters.count() == 0 {
            return Err("company_currency_probe_failed");
        }
        let Some(identified) = self.identified else {
            return Err("company_base_currency_undetermined");
        };
        if !identified.is_inr() {
            return Err("company_base_currency_not_inr");
        }
        Ok(ClassifiedCurrencyWitness(
            PartyLedgerMasterCurrencyAssertion {
                assertion: OutstandingsCurrencyAssertion::Inr,
                decimal_places: identified.decimal_places(),
                currency_read_extent: self.extent,
                base: Some(identified.base().clone()),
            },
            ClassifiedBase(()),
        ))
    }
}

/// `CompanyCurrencyRead::admit_inr` refused to label this company's figures
/// as INR. The code is one of that function's static reasons, never data.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct CurrencyAdmissionRefusal(pub(crate) &'static str);

/// Whether an opening read admits a book with several Currency masters (#683).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SeveralCurrencyOpening {
    /// Refused as `company_several_currency_masters`: every reader but one.
    Refused,
    /// Admitted at the book's first day only, for `ledger_movement`.
    AtFirstDay,
}

/// Proof that an opening read of a book with several Currency masters was
/// pinned at the book's first day, through the INR base Tally identifies.
///
/// Only from that day does a composite mark every foreign balance; from a later
/// day a foreign party balance reads as a plain rupee figure that no composite
/// test sees (TALLY_PROTOCOL_REFERENCE §8.2n). So [`Self::at`] builds none for a
/// later date, and nothing that sets ledgers aside by currency is reachable
/// without one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SeveralCurrencyFirstDay {
    /// The ledgers whose opening at that day is a currency composite (rule 3).
    composite_openings: std::collections::BTreeSet<String>,
}

impl SeveralCurrencyFirstDay {
    /// Built only after Tally identified an INR base among the masters, and
    /// only when `from` is the book's first day.
    fn at(
        books_from: &TallyDate,
        from: &TallyDate,
        _base: &IdentifiedBaseCurrency,
    ) -> Option<Self> {
        (books_from == from).then(|| Self {
            composite_openings: std::collections::BTreeSet::new(),
        })
    }

    /// A first-day admission with the given rule-3 set, for the movement's
    /// tests, which classify captured answers without a runtime read.
    #[cfg(test)]
    pub(crate) fn for_tests(composite_openings: std::collections::BTreeSet<String>) -> Self {
        Self { composite_openings }
    }

    /// The ledgers whose opening export gave a composite at the first day.
    pub(crate) fn composite_openings(&self) -> &std::collections::BTreeSet<String> {
        &self.composite_openings
    }
}

/// Rule 3 (#683): the ledgers whose opening is a currency composite, judged by
/// the classifier `trial_balance` uses.
fn composite_opening_names(ledgers: &[TallyLedger]) -> std::collections::BTreeSet<String> {
    ledgers
        .iter()
        .filter(|ledger| {
            ledger
                .opening_balance
                .as_deref()
                .is_some_and(bridge_tally_protocol::currency_composite::is_balance_composite)
        })
        .map(|ledger| ledger.name.clone())
        .collect()
}

/// `ledger_movement`'s opening read: the ledgers, the extent they were read
/// under, and, for a book with several Currency masters, its first-day
/// admission (#683).
#[derive(Debug)]
pub(crate) struct MovementLedgerOpening {
    pub(crate) ledgers: Vec<TallyLedger>,
    pub(crate) extent: CompanyBookExtent,
    pub(crate) several_currency: Option<SeveralCurrencyFirstDay>,
    pub(crate) evidence: RuntimeReadEvidence,
}

/// One BOOKSFROM-pinned ledger export and the book extent it was read under:
/// the opening and closing extents were equal, or the read refused.
#[derive(Debug)]
pub(crate) struct LedgerListing {
    pub(crate) ledgers: Vec<TallyLedger>,
    /// The `SVFROMDATE` the export was pinned to (the admitted BOOKSFROM).
    pub(crate) opening_as_of: TallyDate,
    pub(crate) extent: CompanyBookExtent,
    pub(crate) evidence: RuntimeReadEvidence,
}

/// A ledger export and, when asked for, the group collection read in the same
/// bracket.
struct LedgerOpeningRead {
    listing: LedgerListing,
    groups: Option<Vec<bridge_tally_protocol::TallyNamedMaster>>,
    several_currency: Option<SeveralCurrencyFirstDay>,
}

/// The compliance ledger records, the group collection read with them, the
/// ledgers set aside by currency (bridge#551), and the book extent the whole
/// read was pinned under (#630).
#[derive(Debug)]
pub(crate) struct PartyLedgerMasterListing {
    pub(crate) records: Vec<bridge_tally_protocol::PartyLedgerMasterRecord>,
    /// Each record's ledger GUID, by ledger name, as the same rows carried it.
    pub(crate) ledger_guids: std::collections::BTreeMap<String, String>,
    pub(crate) groups: Vec<bridge_tally_protocol::TallyNamedMaster>,
    /// Ledgers kept in another currency, set aside by name.
    pub(crate) foreign_currency_ledgers_excluded:
        Vec<bridge_tally_protocol::native_outstandings::ForeignCurrencyLedger>,
    /// Base-currency ledgers set aside because a balance is a currency composite.
    pub(crate) mixed_currency_ledgers_excluded: Vec<String>,
    /// The set-aside ledgers' master records, which only a register reads (#683).
    pub(crate) set_aside_masters: Vec<
        bridge_tally_protocol::ParsedSourceRecord<bridge_tally_protocol::PartyLedgerMasterRecord>,
    >,
    /// Whether the census that counted the book was checked against the
    /// company's own ledger count (#938); `None` when no census ran.
    pub(crate) count_cross_check: Option<crate::tally::connection::CountCrossCheck>,
    /// The master request's SVFROMDATE (the admitted BOOKSFROM).
    pub(crate) opening_as_of: TallyDate,
    pub(crate) extent: CompanyBookExtent,
    pub(crate) evidence: RuntimeReadEvidence,
}

/// The result of the existing Tally currency probe, retaining the extent that
/// bracketed it so a monetary document cannot separate the two facts.
#[derive(Debug, Clone)]
pub(crate) struct CompanyCurrencyRead {
    currency: CompanyCurrency,
    extent: CompanyBookExtent,
}

impl CompanyCurrencyRead {
    pub(crate) fn admit_inr(self) -> Result<PartyLedgerMasterCurrencyAssertion, &'static str> {
        match (self.currency_count(), self.is_inr()) {
            (1, true) => {
                Ok(self.bind_party_ledger_master_assertion(OutstandingsCurrencyAssertion::Inr))
            }
            (0, _) => Err("company_currency_probe_failed"),
            (1, false) => Err("company_base_currency_not_inr"),
            _ => Err("company_base_currency_undetermined"),
        }
    }

    pub(crate) fn currency_count(&self) -> usize {
        self.currency.currency_count
    }

    pub(crate) fn is_inr(&self) -> bool {
        self.currency.is_inr
    }

    pub(crate) fn bind_party_ledger_master_assertion(
        self,
        assertion: OutstandingsCurrencyAssertion,
    ) -> PartyLedgerMasterCurrencyAssertion {
        PartyLedgerMasterCurrencyAssertion {
            assertion,
            decimal_places: self.currency.decimal_places,
            base: bridge_tally_protocol::native_outstandings::BaseCurrencyName::of_single_master(
                &self.currency,
            ),
            currency_read_extent: self.extent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutstandingsReadStrategy {
    NativeBills,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OutstandingsLoadResult {
    Complete {
        report: Box<OutstandingsReport>,
        /// The read path that produced `report`, preserved separately from
        /// every count so an empty result cannot be mislabeled as another
        /// strategy.
        read_strategy: OutstandingsReadStrategy,
        currency_assertion: OutstandingsCurrencyAssertion,
        /// The date whose distance from `report.as_of_yyyymmdd` determines
        /// the serialized ageing buckets. Consumers must disclose this rather
        /// than inferring it from the read path.
        ageing_anchor: OutstandingsAgeingAnchor,
        synced_at_unix_ms: i64,
        /// Total exposure carrying no bill reference, when the read path can
        /// establish it. `None` means "not computed", which is not the same as
        /// zero and must never be rendered as zero. The native path recovers
        /// it exactly from the ledger closing balances.
        ///
        /// It matters more than its size suggests. On a bulk book measured
        /// 2026-08-07 the named bills totalled Rs 10.36 lakh while the
        /// unallocated remainder was Rs 2.79 crore -- so a screen showing only
        /// the bills would be short by 96% with nothing to indicate it.
        #[serde(skip_serializing_if = "Option::is_none")]
        unallocated_total: Option<ExactDecimal>,
        /// Complete per-party unallocated exposure, largest first. The
        /// frontend applies its display limit locally so the same data can
        /// also power complete statement exports without a duplicate payload.
        ///
        /// On a book where most balances carry no bill reference, the ageing
        /// buckets describe a rounding error and this list is the actual
        /// answer -- so it is surfaced rather than collapsed into the single
        /// total above. Empty when the path cannot establish it.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        statement_unallocated_by_party: Vec<UnallocatedParty>,
        /// Every open bill the native reports returned. The frontend applies
        /// its display limit locally; this uncapped source is also what the
        /// complete statement export consumes.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        statement_open_bills: Vec<OpenBillRow>,
    },
    Partial {
        #[serde(flatten)]
        reason: OutstandingsPartialReason,
        synced_at_unix_ms: i64,
    },
    /// Some ledgers were left out with their bills: ledgers kept in another
    /// currency (bridge#551), base-currency ledgers with a value Tally wrote
    /// as a currency composite (bridge#642), or both. A partial result:
    /// `base_currency_ledgers` describes the plain base-currency ledgers only,
    /// and no figure for the whole book exists. Its reasons are derived from
    /// `exclusions`, never stored. Only a read under a classified witness can
    /// build it, since it carries that witness's [`ClassifiedBase`].
    #[serde(rename = "partial")]
    BaseCurrencyLedgersOnly {
        #[serde(skip)]
        classified: ClassifiedBase,
        #[serde(flatten)]
        exclusions: CurrencyExclusions,
        synced_at_unix_ms: i64,
        base_currency_ledgers: Box<BaseCurrencyLedgersOutstandings>,
    },
    /// Ledgers were set aside as for [`Self::BaseCurrencyLedgersOnly`], and
    /// the read then withheld every figure for `reason`: on a book whose bills
    /// all belong to set-aside ledgers, no row is left to confirm the as-of
    /// date by (bridge#2071). It names the set-aside ledgers beside its
    /// reason, so neither hides the other. Only a read under a classified
    /// witness can build it.
    #[serde(rename = "partial")]
    WithheldWithLedgersSetAside {
        #[serde(skip)]
        classified: ClassifiedBase,
        #[serde(flatten)]
        reason: OutstandingsPartialReason,
        #[serde(flatten, serialize_with = "CurrencyExclusions::serialize_ledgers")]
        exclusions: CurrencyExclusions,
        synced_at_unix_ms: i64,
    },
}

/// The ledgers an outstandings read set aside by currency, never both empty:
/// [`Self::new`] refuses that, so a result carrying one is partial by
/// construction. Every reason is derived from which list is non-empty, so no
/// reason can disagree with the lists (bridge#642).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrencyExclusions {
    foreign: Vec<ForeignCurrencyLedger>,
    mixed: Vec<String>,
}

impl CurrencyExclusions {
    /// The one reason every such result carries, whatever it set aside.
    pub const PARTIAL_REASON: &'static str = "currency_ledgers_excluded";

    /// `None` when nothing was set aside: the figures then describe the whole
    /// book and the result is complete.
    pub fn new(foreign: Vec<ForeignCurrencyLedger>, mixed: Vec<String>) -> Option<Self> {
        (!foreign.is_empty() || !mixed.is_empty()).then_some(Self { foreign, mixed })
    }

    /// What was set aside, each code present exactly when its list is
    /// non-empty; foreign first. Never empty.
    pub fn partial_reasons(&self) -> Vec<&'static str> {
        let mut reasons = Vec::with_capacity(2);
        if !self.foreign.is_empty() {
            reasons.push("foreign_currency_ledgers_excluded");
        }
        if !self.mixed.is_empty() {
            reasons.push("mixed_currency_ledgers_excluded");
        }
        reasons
    }

    /// The evidence log's reason: the derived codes joined by `+`.
    pub fn evidence_reason(&self) -> String {
        self.partial_reasons().join("+")
    }

    pub fn into_parts(self) -> (Vec<ForeignCurrencyLedger>, Vec<String>) {
        (self.foreign, self.mixed)
    }

    /// The two lists without this type's own reason, for a result whose
    /// reason is another's.
    fn serialize_ledgers<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("CurrencyExclusions", 2)?;
        state.serialize_field("foreign_currency_ledgers_excluded", &self.foreign)?;
        state.serialize_field("base_currency_ledgers_mixed_excluded", &self.mixed)?;
        state.end()
    }
}

impl Serialize for CurrencyExclusions {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("CurrencyExclusions", 4)?;
        state.serialize_field("reason_code", Self::PARTIAL_REASON)?;
        state.serialize_field("partial_reasons", &self.partial_reasons())?;
        state.serialize_field("foreign_currency_ledgers_excluded", &self.foreign)?;
        state.serialize_field("base_currency_ledgers_mixed_excluded", &self.mixed)?;
        state.end()
    }
}

/// The figures of [`OutstandingsLoadResult::Complete`] over the base-currency
/// ledgers of a book that also holds foreign-currency ones (bridge#551).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BaseCurrencyLedgersOutstandings {
    pub report: OutstandingsReport,
    pub currency_assertion: OutstandingsCurrencyAssertion,
    pub ageing_anchor: OutstandingsAgeingAnchor,
    pub unallocated_total: ExactDecimal,
    pub statement_unallocated_by_party: Vec<UnallocatedParty>,
    pub statement_open_bills: Vec<OpenBillRow>,
}

/// A machine-readable reason for withholding outstandings totals. The stable
/// `reason_code` serialization stays compatible with the frontend while the
/// exceptional variants carry their diagnostic values as separate, typed
/// fields rather than asking presentation code to parse a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutstandingsPartialReason {
    pub reason_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_as_of_yyyymmdd: Option<TallyDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tally_as_of_yyyymmdd: Option<TallyDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreign_currency_ledger_name: Option<String>,
}

impl OutstandingsPartialReason {
    pub fn code(reason_code: impl Into<String>) -> Self {
        Self {
            reason_code: reason_code.into(),
            requested_as_of_yyyymmdd: None,
            tally_as_of_yyyymmdd: None,
            foreign_currency_ledger_name: None,
        }
    }

    fn refused_as_of(requested_as_of: &TallyDate, tally_as_of: &TallyDate) -> Self {
        Self {
            reason_code: "native_outstandings_as_of_refused".to_string(),
            requested_as_of_yyyymmdd: Some(requested_as_of.clone()),
            tally_as_of_yyyymmdd: Some(tally_as_of.clone()),
            foreign_currency_ledger_name: None,
        }
    }

    pub fn foreign_currency_ledger_balance(ledger_name: String) -> Self {
        Self {
            reason_code: "company_foreign_currency_ledger_balance".to_string(),
            requested_as_of_yyyymmdd: None,
            tally_as_of_yyyymmdd: None,
            foreign_currency_ledger_name: Some(ledger_name),
        }
    }
}

/// Flattens both native reports into displayable bill rows, oldest first.
///
const MISSING_BILL_REFERENCE_LABEL: &str = "No reference reported";

fn all_open_bill_rows(
    receivable: &[bridge_tally_protocol::native_outstandings::NativeBillRow],
    payable: &[bridge_tally_protocol::native_outstandings::NativeBillRow],
    ageing_anchor: OutstandingsAgeingAnchor,
    as_of: &TallyDate,
) -> Vec<OpenBillRow> {
    let mut rows = receivable
        .iter()
        .map(|row| (row, ExposureDirection::Receivable))
        .chain(payable.iter().map(|row| (row, ExposureDirection::Payable)))
        .filter_map(|(row, kind)| {
            // Neither the amount nor the age can fail, so no row is ever
            // dropped for an error here (bridge#1097).
            let amount = row.closing_balance.magnitude();
            // Tally can retain a fully settled native bill row with BILLCL=0.
            // It is not an open exposure and must be removed at this native
            // boundary before any statement or working-paper consumer sees it.
            if amount.is_zero() {
                return None;
            }
            let anchor_date = match ageing_anchor {
                OutstandingsAgeingAnchor::DueDate => &row.due_date,
                OutstandingsAgeingAnchor::BillDate => &row.bill_date,
            };
            // A bill whose anchor date is after `as_of` has no age yet.
            let age_days = DateSpan::new(anchor_date, as_of).map(|span| span.days());
            Some(OpenBillRow {
                party: row.party.clone(),
                reference: if row.reference.trim().is_empty() {
                    MISSING_BILL_REFERENCE_LABEL.to_string()
                } else {
                    row.reference.clone()
                },
                bill_date: row.bill_date.as_str().to_string(),
                due_date: row.due_date.as_str().to_string(),
                amount,
                age_days,
                kind,
            })
        })
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| {
        right
            .age_days
            .cmp(&left.age_days)
            .then_with(|| left.party.cmp(&right.party))
            .then_with(|| left.reference.cmp(&right.reference))
    });
    rows
}

/// Returns every unallocated party ranked by exposure, largest first.
///
/// Zero residuals are dropped rather than listed: a party whose ledger agrees
/// exactly with its bills has nothing unallocated, and showing it as a zero row
/// buries the parties that do.
fn all_unallocated_parties(
    residuals: &[bridge_tally_protocol::native_outstandings::PartyResidual],
) -> Vec<UnallocatedParty> {
    let mut ranked = residuals
        .iter()
        .filter(|residual| !residual.amount.is_zero())
        // The amount cannot fail, so no party is dropped for an error
        // (bridge#1097).
        .map(|residual| UnallocatedParty {
            party: residual.party.clone(),
            amount: residual.amount.magnitude(),
            direction: if residual.amount.is_negative() {
                ExposureDirection::Receivable
            } else {
                ExposureDirection::Payable
            },
            opening_balance: residual.opening_balance.clone(),
            composition: Some(if residual.bill_wise_on {
                UnallocatedComposition::BillWiseLedgerComponentsNotSeparated
            } else {
                UnallocatedComposition::NotBillWiseLedger
            }),
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| {
        right
            .amount
            .cmp_magnitude(&left.amount)
            .then_with(|| left.party.cmp(&right.party))
    });
    ranked
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenBillRow {
    pub party: String,
    pub reference: String,
    pub bill_date: String,
    pub due_date: String,
    pub amount: ExactDecimal,
    pub age_days: Option<u32>,
    /// Direction of the native report that returned this bill. A supplier
    /// advance can still be receivable, so this is balance direction rather
    /// than party role.
    pub kind: ExposureDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExposureDirection {
    Receivable,
    Payable,
}

impl ExposureDirection {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Receivable => "Receivable",
            Self::Payable => "Payable",
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutstandingsAgeingAnchor {
    #[default]
    DueDate,
    BillDate,
}

impl OutstandingsAgeingAnchor {
    pub const fn label(self) -> &'static str {
        match self {
            Self::DueDate => "Due date",
            Self::BillDate => "Bill date",
        }
    }

    const fn native_anchor(self) -> NativeAgeingAnchor {
        match self {
            Self::DueDate => NativeAgeingAnchor::DueDate,
            Self::BillDate => NativeAgeingAnchor::BillDate,
        }
    }
}

/// What the data Bridge holds can say about an unallocated amount, without
/// reading vouchers. It is deliberately NOT "on account": on a bill-wise ledger
/// the amount is the net of on-account entries and of any opening balance not
/// allocated to a reference, and only voucher rows tell those apart (#945).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnallocatedComposition {
    /// The ledger's bill-wise flag is off: it keeps no bills, so what it carries
    /// has no bill reference. (The label follows the flag alone; it does not
    /// claim the residual is the ledger's whole balance.)
    NotBillWiseLedger,
    /// The residual of a bill-wise ledger after its named bills: on-account
    /// entries, an opening balance not allocated to a reference, notes with no
    /// reference and anything else are not separated.
    BillWiseLedgerComponentsNotSeparated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnallocatedParty {
    pub party: String,
    pub amount: ExactDecimal,
    pub direction: ExposureDirection,
    /// The ledger's own opening balance as of the start of the books, shown and
    /// never interpreted. `None` when Tally sent none (an empty element is
    /// unknown, not zero) or the row was not built from a ledger snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_balance: Option<ExactDecimal>,
    /// What the ledger's bill-wise flag says about the amount; it also carries
    /// that flag (`NotBillWiseLedger` is flag off), so the two cannot disagree.
    /// `None` for a row not built from a ledger snapshot (older saved rows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<UnallocatedComposition>,
}

fn partial_result(reason: impl Into<OutstandingsPartialReason>) -> OutstandingsLoadResult {
    OutstandingsLoadResult::Partial {
        reason: reason.into(),
        synced_at_unix_ms: chrono::Utc::now().timestamp_millis(),
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum OpeningBoundaryObservationError {
    #[error("opening_period_not_honoured")]
    Period(NativeLedgerExportPeriodError),
    #[error("opening_boundary_profile_not_observed")]
    Unobserved,
    #[error("opening_boundary_profile_changed")]
    Changed,
}

pub(crate) fn observed_opening_boundary(
    profile: &bridge_tally_core::CapabilityProfile,
) -> Result<DateBoundaryProfile, OpeningBoundaryObservationError> {
    use bridge_tally_core::{CapabilityFeatureId, CapabilityState, EvidenceConfidence};
    let product = profile
        .product
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    let observed = profile
        .features
        .get(&CapabilityFeatureId::ProductAndMode)
        .is_some_and(|feature| {
            feature.state == CapabilityState::Supported
                && feature.confidence == EvidenceConfidence::Observed
        });
    if !observed || product != "tallyprime" {
        return Err(OpeningBoundaryObservationError::Unobserved);
    }
    match profile.mode.as_deref() {
        Some(mode)
            if mode.eq_ignore_ascii_case("education")
                || mode.eq_ignore_ascii_case("educational") =>
        {
            Ok(DateBoundaryProfile::EducationRestricted)
        }
        Some(mode) if mode.eq_ignore_ascii_case("licensed") => {
            Ok(DateBoundaryProfile::ModeAgnostic)
        }
        _ => Err(OpeningBoundaryObservationError::Unobserved),
    }
}

/// An invoice plan's reads on `client` (#1337). First the plan's precheck is
/// asked, on the marks the queue read as its binding reads began and the
/// currencies it read: the currency and the size limit are judged, as the
/// build judges them, before any read of the plan is sent. Then the reads, in
/// the order the admission makes them: a note's original invoice (#2346), the
/// compliance listing, the rates, the voucher types, the
/// number, the number's control, a Purchase's supplier-bill months (#628),
/// the company's registration, the company
/// object's HSN/SAC fields and the groups' (always read here, though the build
/// reads the groups only when a ledger's own row defers to them). Each goes
/// through the identity-bracketed paired read, and the listing through the
/// bracketed source read.
async fn read_invoice_plan(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
    plan: &super::approved_import::InvoiceReadPlan,
    marks: &str,
    currencies: &str,
) -> anyhow::Result<(super::approved_import::InvoiceAnswers, RuntimeReadEvidence)> {
    use super::approved_import::InvoicePrecheckInput;
    async fn paired(
        client: &TallyClient,
        identity: &VerifiedCompanyIdentity,
        request: &super::agent_read_request::AgentReadRequest,
        evidence: &mut RuntimeReadEvidence,
    ) -> anyhow::Result<String> {
        let (read, read_evidence) = fetch_admitted_agent_read(client, identity, request.clone())
            .await
            .map_err(|error| with_read_evidence(error, evidence.clone()))?;
        *evidence = evidence.clone().combine(read_evidence);
        Ok(read.body)
    }
    let mut evidence = RuntimeReadEvidence::empty();
    let mut answers = super::approved_import::InvoiceAnswers {
        marks: Some(marks.to_string()),
        ..Default::default()
    };
    (plan.precheck)(&InvoicePrecheckInput {
        marks,
        currencies,
        company_guid: identity.company_guid(),
    })?;
    if let Some(request) = &plan.original_invoice {
        answers.original_invoice = Some(paired(client, identity, request, &mut evidence).await?);
    }
    let currency_read = read_classified_currency_with_extent(client, identity)
        .await
        .map_err(|error| with_read_evidence(error, evidence.clone()))?;
    let assertion = admitted_listing_assertion(&currency_read)
        .map_err(|error| with_read_evidence(error, evidence.clone()))?;
    let (source, source_evidence) = read_party_ledger_master_source(
        client,
        identity,
        assertion,
        &BalanceDateBasis::HostToday(plan.listing_as_of.clone()),
        &ComplianceScope::Ledgers(plan.listing_ledgers.clone()),
    )
    .await
    .map_err(|error| {
        with_read_evidence(error, evidence.clone().combine(currency_read.evidence()))
    })?;
    let listing = party_ledger_listing(&currency_read, source, source_evidence);
    evidence = evidence.combine(listing.evidence.clone());
    answers.listing = Some(listing);
    answers.rates = Some(paired(client, identity, &plan.rates, &mut evidence).await?);
    answers.voucher_types =
        Some(paired(client, identity, &plan.voucher_types, &mut evidence).await?);
    for month in &plan.number {
        answers
            .number
            .push(paired(client, identity, month, &mut evidence).await?);
    }
    if let Some(request) = &plan.number_control {
        answers.number_control = Some(paired(client, identity, request, &mut evidence).await?);
    }
    // Each supplier-bill month is paired with the number month at its place;
    // lists of two lengths are never zipped. Before a month is sent the
    // admission's rule names which of its two reads to send, or refuses it;
    // when that read fails in transport the rule may refuse it; after a
    // refusal nothing more is sent.
    if !plan.supplier_bills.is_empty() && plan.supplier_bills.len() != plan.number.len() {
        return Err(with_read_evidence(
            anyhow::Error::new(
                super::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent,
            ),
            evidence,
        ));
    }
    for (index, month) in plan.supplier_bills.iter().enumerate() {
        use super::approved_import::{
            ApprovedImportAdmissionError, SupplierBillAnswer, SupplierBillSend, SupplierBillStep,
        };
        let number = answers.number.get(index).map(String::as_str);
        let sent = (plan.supplier_bill_rule)(month, SupplierBillStep::Unsent(number))
            .map_err(|refusal| with_read_evidence(anyhow::Error::new(refusal), evidence.clone()))?;
        let request = match (sent, &month.supplier_ledger) {
            (SupplierBillSend::Month, _) => &month.request,
            (SupplierBillSend::SupplierLedger, Ok(request)) => request,
            // The rule never names a read the plan does not carry.
            (SupplierBillSend::SupplierLedger, Err(_)) => {
                return Err(with_read_evidence(
                    anyhow::Error::new(ApprovedImportAdmissionError::AdmissionInconsistent),
                    evidence,
                ));
            }
        };
        let answer = match paired(client, identity, request, &mut evidence).await {
            Ok(answer) => answer,
            Err(error) => {
                let refusal = error
                    .chain()
                    .find_map(|cause| cause.downcast_ref::<TallyTransportError>())
                    .and_then(|transport| {
                        let step = SupplierBillStep::Failed {
                            sent,
                            code: transport.safe_code(),
                        };
                        (plan.supplier_bill_rule)(month, step).err()
                    });
                return Err(match refusal {
                    // The failed read's evidence stays with the refusal.
                    Some(refusal) => {
                        let read = error
                            .downcast_ref::<RuntimeReadFailure>()
                            .map_or_else(|| evidence.clone(), |read| read.evidence.clone());
                        with_read_evidence(anyhow::Error::new(refusal), read)
                    }
                    None => error,
                });
            }
        };
        answers.supplier_bills.push(match sent {
            SupplierBillSend::Month => SupplierBillAnswer::Month(answer),
            SupplierBillSend::SupplierLedger => SupplierBillAnswer::SupplierLedger(answer),
        });
    }
    answers.registration = Some(paired(client, identity, &plan.registration, &mut evidence).await?);
    answers.company_hsn = Some(paired(client, identity, &plan.company_hsn, &mut evidence).await?);
    answers.group_hsn = Some(paired(client, identity, &plan.group_hsn, &mut evidence).await?);
    Ok((answers, evidence))
}

/// The classified currency read on `client`, pinned between two equal book
/// extents inside the identity brackets. The existing detection and the queue's
/// re-read of an invoice's masters (#1337) both make it.
async fn read_classified_currency_with_extent(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
) -> anyhow::Result<ClassifiedCompanyCurrencyRead> {
    let mut evidence = RuntimeReadEvidence::empty();
    let result = async {
        bracket_verified_company_identity(client, identity).await?;
        let extent = client.fetch_company_book_extent(identity).await?;
        let (masters, identified) = read_classified_currency(client, identity, &mut evidence)
            .await
            .map_err(|error| LedgerReadRequest::BaseCurrency.failed(error))?;
        let closing_extent = client.fetch_company_book_extent(identity).await?;
        if closing_extent != extent {
            return Err(anyhow::Error::new(
                PairedReadValidationError::CurrencyExtent,
            ));
        }
        bracket_verified_company_identity(client, identity).await?;
        Ok(ClassifiedCompanyCurrencyRead {
            masters,
            identified,
            extent,
            evidence: evidence.clone(),
        })
    }
    .await;
    result.map_err(|error| with_read_evidence(error, evidence))
}

/// The compliance read's currency assertion, from the classified currency read
/// it was pinned under; a book whose base is not INR is refused here.
fn admitted_listing_assertion(
    currency_read: &ClassifiedCompanyCurrencyRead,
) -> anyhow::Result<PartyLedgerMasterCurrencyAssertion> {
    Ok(currency_read
        .clone()
        .admit_inr_classified()
        .map_err(|code| {
            with_read_evidence(
                anyhow::Error::new(CurrencyAdmissionRefusal(code)),
                currency_read.evidence(),
            )
        })?
        .into_compliance_assertion())
}

/// The listing a source read makes, with the extent the whole read was pinned
/// under (#630) and the evidence of both reads.
fn party_ledger_listing(
    currency_read: &ClassifiedCompanyCurrencyRead,
    source: PartyLedgerMasterSource,
    source_evidence: RuntimeReadEvidence,
) -> PartyLedgerMasterListing {
    let evidence = currency_read.evidence().combine(source_evidence);
    let groups = source.groups.clone();
    let foreign = source.foreign_currency_ledgers_excluded.clone();
    let mixed = source.mixed_currency_ledgers_excluded.clone();
    let set_aside_masters = source.set_aside_masters.clone();
    let count_cross_check = source.count_cross_check;
    // The master request's SVFROMDATE (the admitted BOOKSFROM): each opening is as of it.
    let opening_as_of = source.from.clone();
    let ledger_guids = source
        .rows
        .iter()
        .map(|row| (row.name.clone(), row.guid.clone()))
        .collect();
    let records = source
        .rows
        .into_iter()
        .map(|row| bridge_tally_protocol::PartyLedgerMasterRecord {
            ledger: TallyLedger {
                name: row.name,
                parent: row.parent,
                party_gstin: row.party_gstin,
                opening_balance: Some(row.opening_balance.as_str().to_string()),
            },
            fields: row.fields,
        })
        .collect();
    PartyLedgerMasterListing {
        records,
        ledger_guids,
        groups,
        foreign_currency_ledgers_excluded: foreign,
        mixed_currency_ledgers_excluded: mixed,
        set_aside_masters,
        count_cross_check,
        opening_as_of,
        extent: currency_read.extent.clone(),
        evidence,
    }
}

/// One party ledger source read on `client`: the opening product and mode,
/// the identity bracket, the paired master, balance and group reads, the
/// closing bracket and mode. The existing listing and the queue's re-read of an
/// invoice's masters (#1337) both make it, so the queue's is the read the
/// build's is.
async fn read_party_ledger_master_source(
    client: &TallyClient,
    identity: &VerifiedCompanyIdentity,
    currency_assertion: PartyLedgerMasterCurrencyAssertion,
    basis: &BalanceDateBasis,
    scope: &ComplianceScope,
) -> anyhow::Result<(PartyLedgerMasterSource, RuntimeReadEvidence)> {
    let mut evidence = RuntimeReadEvidence::empty();
    let result = async {
        let (boundary_profile, opening_evidence) = observe_read_boundary(client).await?;
        evidence = opening_evidence;
        bracket_verified_company_identity(client, identity).await?;
        let (source, count_evidence) = client
            .fetch_party_ledger_master_source(
                identity,
                boundary_profile,
                currency_assertion,
                basis,
                scope,
            )
            .await?;
        evidence = TallyRuntime::party_ledger_master_source_evidence(&source, evidence.clone())
            .combine(count_evidence);
        bracket_verified_company_identity(client, identity).await?;
        let closing_evidence = confirm_read_boundary(client, boundary_profile).await?;
        evidence = evidence.clone().combine(closing_evidence);
        Ok((source, evidence.clone()))
    }
    .await;
    result.map_err(|error| with_read_evidence(error, evidence))
}

async fn observe_read_boundary(
    client: &TallyClient,
) -> anyhow::Result<(DateBoundaryProfile, RuntimeReadEvidence)> {
    let (probe, evidence) = client.probe_with_wire_evidence().await?;
    let boundary = observed_opening_boundary(&probe.profile)
        .map_err(|error| with_read_evidence(error.into(), evidence.clone()))?;
    Ok((boundary, evidence))
}

async fn confirm_read_boundary(
    client: &TallyClient,
    opening_profile: DateBoundaryProfile,
) -> anyhow::Result<RuntimeReadEvidence> {
    // Repeat the observed product/mode admission. A change to Education changes
    // the boundary rules for the same operation; release and licence tier are
    // retained as observed facts and do not categorically refuse the read.
    let (closing_profile, evidence) = observe_read_boundary(client).await?;
    if closing_profile != opening_profile {
        return Err(with_read_evidence(
            OpeningBoundaryObservationError::Changed.into(),
            evidence,
        ));
    }
    Ok(evidence)
}

fn ledger_opening_period(
    profile: DateBoundaryProfile,
    books_from: &TallyDate,
    last_voucher_date: &TallyDate,
    requested_from: Option<&TallyDate>,
) -> Result<NativeLedgerExportPeriod, NativeLedgerExportPeriodError> {
    let from = requested_from.unwrap_or(books_from);
    if from < books_from {
        return Err(NativeLedgerExportPeriodError::InvalidRange);
    }
    // The export does not fetch closing balances; `to` only avoids an inverted
    // request when the requested opening follows the last posted voucher.
    let to = if requested_from.is_some() {
        last_voucher_date.max(from)
    } else {
        last_voucher_date
    };
    NativeLedgerExportPeriod::new(profile, from.clone(), to.clone())
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum NativeLedgerIdentityAdmissionError {
    #[error("native_ledger_identity_duplicate")]
    Duplicate,
    #[error("native_ledger_master_id_invalid")]
    InvalidMasterId,
}

#[cfg(test)]
fn admit_native_ledger_opening_rows(
    xml: &str,
    company_guid: &str,
) -> anyhow::Result<Vec<TallyLedger>> {
    admit_native_ledger_opening_rows_as(xml, company_guid, SeveralCurrencyOpening::Refused)
}

fn admit_native_ledger_opening_rows_as(
    xml: &str,
    company_guid: &str,
    several_currency: SeveralCurrencyOpening,
) -> anyhow::Result<Vec<TallyLedger>> {
    let parsed = match several_currency {
        SeveralCurrencyOpening::Refused => {
            parse_native_ledger_source_records_with_evidence(xml, company_guid)?
        }
        // A composite opening is kept as text, to set its ledger aside by name
        // (§8.2n); any other value that is not a decimal still refuses.
        SeveralCurrencyOpening::AtFirstDay => {
            bridge_tally_protocol::parse_native_ledger_source_records_keeping_composite_openings(
                xml,
                company_guid,
            )?
        }
    };
    if !parsed.evidence.duplicate_identities.is_empty() {
        return Err(NativeLedgerIdentityAdmissionError::Duplicate.into());
    }
    // The parser commits duplicate GUIDs and textual aliases. MASTERID is a
    // numeric identity, so leading-zero spellings must not create another row.
    let mut master_ids = std::collections::HashSet::new();
    for record in &parsed.records {
        let master_id = record
            .identities
            .master_id
            .as_deref()
            .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or(NativeLedgerIdentityAdmissionError::InvalidMasterId)?;
        if !master_ids.insert(master_id) {
            return Err(NativeLedgerIdentityAdmissionError::Duplicate.into());
        }
    }
    Ok(parsed
        .records
        .into_iter()
        .map(|record| record.record)
        .collect())
}

#[cfg(test)]
#[path = "runtime_ledger_opening_tests.rs"]
mod ledger_opening_tests;

#[cfg(test)]
#[path = "runtime_financial_mode_tests.rs"]
mod financial_mode_tests;

#[cfg(test)]
#[path = "runtime_agent_read_evidence_tests.rs"]
mod agent_read_evidence_tests;

#[cfg(test)]
#[path = "runtime_audit_part_tests.rs"]
mod audit_part_tests;

#[cfg(test)]
#[path = "runtime_party_evidence_tests.rs"]
mod party_evidence_tests;

#[cfg(test)]
#[path = "runtime_import_admission_tests.rs"]
mod import_admission_tests;

enum NativeLedgerSnapshotPeriodAdmission {
    Period(NativeLedgerSnapshotPeriod),
    Partial(OutstandingsLoadResult),
}

enum NativeLedgerSnapshotAdmission {
    Snapshot(ClassifiedLedgerSnapshot),
    Partial(OutstandingsLoadResult),
}

/// A one-master base for tests that build a witness without a currency read.
/// Their captured ledger snapshots predate `CURRENCYNAME`, so every ledger's
/// currency is absent and classifies as this base.
#[cfg(test)]
pub(crate) fn single_master_base_for_tests() -> Option<BaseCurrencyName> {
    BaseCurrencyName::of_single_master(&CompanyCurrency {
        symbol: "I\u{20b9}".to_string(),
        mailing_name: "INR".to_string(),
        currency_count: 1,
        decimal_places: 2,
        is_inr: true,
        names: vec!["I\u{20b9}".to_string()],
    })
}

/// A one-master INR witness bound to `extent_xml`, the company extent a test
/// scripts for the read, as a currency read would have observed it.
#[cfg(test)]
pub(crate) fn inr_witness_for_tests(
    extent_xml: &str,
    identity: &VerifiedCompanyIdentity,
) -> PartyLedgerMasterCurrencyAssertion {
    PartyLedgerMasterCurrencyAssertion {
        assertion: OutstandingsCurrencyAssertion::Inr,
        decimal_places: 2,
        base: single_master_base_for_tests(),
        currency_read_extent:
            bridge_tally_protocol::outstandings_shared::parse_company_book_extent_v2(
                extent_xml,
                &identity.company_book_extent_expectation().unwrap(),
            )
            .unwrap(),
    }
}

/// What a native outstandings read compares each ledger's own currency with
/// (bridge#551).
enum LedgerClassification {
    /// The base Currency master's NAME.
    Against(BaseCurrencyName),
    /// A witness without a known base: every ledger refuses as unmatched.
    BaseUnknown,
}

fn admit_native_ledger_snapshot_period(
    boundary_profile: DateBoundaryProfile,
    books_from: TallyDate,
    as_of: TallyDate,
) -> NativeLedgerSnapshotPeriodAdmission {
    match NativeLedgerSnapshotPeriod::new(boundary_profile, books_from, as_of) {
        Ok(period) => NativeLedgerSnapshotPeriodAdmission::Period(period),
        Err(_) => NativeLedgerSnapshotPeriodAdmission::Partial(partial_result(
            "as_of_has_no_valid_window_boundary",
        )),
    }
}

fn admit_native_ledger_snapshot(
    snapshot: anyhow::Result<ClassifiedLedgerSnapshot>,
) -> anyhow::Result<NativeLedgerSnapshotAdmission> {
    match snapshot {
        Ok(snapshot) => Ok(NativeLedgerSnapshotAdmission::Snapshot(snapshot)),
        Err(error) => {
            match error
                .chain()
                .find_map(|cause| cause.downcast_ref::<NativeOutstandingsError>())
            {
                Some(NativeOutstandingsError::ForeignCurrencyLedgerBalance { ledger_name }) => {
                    Ok(NativeLedgerSnapshotAdmission::Partial(partial_result(
                        OutstandingsPartialReason::foreign_currency_ledger_balance(
                            ledger_name.clone(),
                        ),
                    )))
                }
                // The ledgers' own currencies disagree with the base, or one
                // is unobserved where several masters exist: in-band, with
                // the ledger it names when there is one.
                Some(NativeOutstandingsError::LedgerCurrency(refusal)) => {
                    let mut reason = OutstandingsPartialReason::code(refusal.code());
                    reason.foreign_currency_ledger_name = match refusal {
                        LedgerCurrencyRefusal::BaseUnmatched { ledger } => ledger.clone(),
                        LedgerCurrencyRefusal::Unobserved { ledger } => Some(ledger.clone()),
                    };
                    Ok(NativeLedgerSnapshotAdmission::Partial(partial_result(
                        reason,
                    )))
                }
                _ => Err(error),
            }
        }
    }
}

impl From<&str> for OutstandingsPartialReason {
    fn from(value: &str) -> Self {
        Self::code(value)
    }
}

fn native_crosscheck_partial_reason(
    result: &bridge_tally_protocol::native_outstandings::NativeOutstandingsResult,
    requested_as_of: &TallyDate,
) -> Option<OutstandingsPartialReason> {
    match &result.overdue_crosscheck {
        NativeOverdueCrosscheck::Honored => None,
        NativeOverdueCrosscheck::Inconsistent => Some(OutstandingsPartialReason::code(
            "native_overdue_crosscheck_mismatch",
        )),
        NativeOverdueCrosscheck::RefusedAsOf { tally_as_of } => Some(
            OutstandingsPartialReason::refused_as_of(requested_as_of, tally_as_of),
        ),
        NativeOverdueCrosscheck::UnconfirmedAsOfWithoutBillReferences => {
            Some(OutstandingsPartialReason::code(
                WarningCode::NativeOutstandingsAsOfUnconfirmedWithoutBillReferences.as_str(),
            ))
        }
        NativeOverdueCrosscheck::UnconfirmedAsOfWithoutEffectiveDateEvidence => {
            Some(OutstandingsPartialReason::code(
                WarningCode::NativeOutstandingsAsOfUnconfirmedWithoutEffectiveDateEvidence.as_str(),
            ))
        }
    }
}

fn select_date_boundary_profile(
    profile: Option<&bridge_tally_core::CapabilityProfile>,
) -> DateBoundaryProfile {
    let Some(profile) = profile else {
        return DateBoundaryProfile::ModeAgnostic;
    };
    let product = profile
        .product
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    let supported_product = matches!(
        product.as_str(),
        "tallyprime" | "tallyprimeeditlog" | "tallyerp9"
    );
    let education_mode = profile.mode.as_deref().is_some_and(|mode| {
        mode.eq_ignore_ascii_case("education") || mode.eq_ignore_ascii_case("educational")
    });
    if supported_product && education_mode {
        DateBoundaryProfile::EducationRestricted
    } else {
        DateBoundaryProfile::ModeAgnostic
    }
}

#[derive(Debug, Default)]
struct SessionHealth {
    last_success_unix_ms: Option<i64>,
    last_failure_unix_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HealthOutcome {
    TransportSuccess,
    TransportFailure,
    ApplicationRejected,
    Cancelled,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum TallyRuntimeControlError {
    #[error("read_request_cancelled")]
    Cancelled,
    #[error("endpoint_queue_deadline_exceeded")]
    QueueDeadline,
    #[error("endpoint_circuit_cooldown")]
    CircuitCooldown,
    #[error("endpoint_half_open_probe_in_flight")]
    HalfOpenProbeInFlight,
    #[error("endpoint_session_capacity_reached")]
    EndpointSessionCapacity,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum TallyRuntimeReadError {
    #[error("application_response_rejected")]
    ApplicationResponseRejected,
}

#[derive(Clone)]
struct CachedProbe {
    review_id: String,
    observed_at_unix_ms: i64,
    freshness_origin_unix_ms: i64,
    result: TallyProbeResult,
    reserved: bool,
}

struct TallySession {
    session_id: String,
    endpoint: EndpointKey,
    client: TallyClient,
    sequence: AtomicU64,
    active_requests: Mutex<HashMap<String, CancellationToken>>,
    health: Mutex<SessionHealth>,
    cached_probe: RwLock<Option<CachedProbe>>,
    active_ordinary_reads: AtomicU64,
}

impl TallySession {
    fn new(
        endpoint: EndpointKey,
        config: TallyConfig,
        wire: &WireGateConfig,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            session_id: uuid::Uuid::new_v4().to_string(),
            endpoint,
            client: TallyClient::with_wire(config, wire)?,
            sequence: AtomicU64::new(0),
            active_requests: Mutex::new(HashMap::new()),
            health: Mutex::new(SessionHealth::default()),
            cached_probe: RwLock::new(None),
            active_ordinary_reads: AtomicU64::new(0),
        })
    }

    #[cfg(test)]
    fn with_transport_policy(
        endpoint: EndpointKey,
        config: TallyConfig,
        policy: bridge_tally_transport::TransportPolicy,
        wire: &WireGateConfig,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            session_id: uuid::Uuid::new_v4().to_string(),
            endpoint,
            client: TallyClient::with_transport_policy(config, policy, wire)?,
            sequence: AtomicU64::new(0),
            active_requests: Mutex::new(HashMap::new()),
            health: Mutex::new(SessionHealth::default()),
            cached_probe: RwLock::new(None),
            active_ordinary_reads: AtomicU64::new(0),
        })
    }

    fn begin_request(self: &Arc<Self>) -> anyhow::Result<RuntimeRequest> {
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let request_id = format!("{}:{sequence}", self.session_id);
        let cancellation = CancellationToken::new();
        self.active_requests
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally cancellation registry is unavailable"))?
            .insert(request_id.clone(), cancellation.clone());
        Ok(RuntimeRequest {
            session: Arc::clone(self),
            request_id,
            cancellation,
        })
    }

    fn record_result(&self, outcome: HealthOutcome) {
        let Ok(mut health) = self.health.lock() else {
            return;
        };
        let now = chrono::Utc::now().timestamp_millis();
        match outcome {
            HealthOutcome::TransportSuccess => {
                health.last_success_unix_ms = Some(now);
            }
            HealthOutcome::TransportFailure => {
                health.last_failure_unix_ms = Some(now);
            }
            // A rejected/malformed application response proves a responder was
            // reached but must not erase earlier transport failures. Operator
            // cancellation says nothing about endpoint health.
            HealthOutcome::ApplicationRejected | HealthOutcome::Cancelled => {}
        }
    }

    fn cancel(&self, request_id: &str) -> anyhow::Result<bool> {
        let requests = self
            .active_requests
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally cancellation registry is unavailable"))?;
        let Some(token) = requests.get(request_id) else {
            return Ok(false);
        };
        token.cancel();
        Ok(true)
    }

    fn snapshot(
        &self,
        control: Option<EndpointRuntimeSnapshot>,
    ) -> anyhow::Result<TallySessionSnapshot> {
        let (last_success_unix_ms, fallback_last_failure_unix_ms) = {
            let health = self
                .health
                .lock()
                .map_err(|_| anyhow::anyhow!("Tally session health is unavailable"))?;
            (health.last_success_unix_ms, health.last_failure_unix_ms)
        };
        let mut active_request_ids = self
            .active_requests
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally cancellation registry is unavailable"))?
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        active_request_ids.sort();
        let cached_capability_observed_at_unix_ms = self
            .cached_probe
            .read()
            .map_err(|_| anyhow::anyhow!("Tally capability cache is unavailable"))?
            .as_ref()
            .map(|probe| probe.observed_at_unix_ms);
        let (
            consecutive_failures,
            circuit_state,
            circuit_retry_after_unix_ms,
            last_failure_unix_ms,
        ) = match control {
            Some(control) => (
                control.consecutive_failures,
                match control.circuit_state {
                    EndpointCircuitState::Closed => CircuitState::Closed,
                    EndpointCircuitState::Open => CircuitState::Open,
                    EndpointCircuitState::HalfOpen => CircuitState::HalfOpen,
                },
                control.circuit_retry_after_unix_ms,
                control.last_failure_unix_ms,
            ),
            None => (0, CircuitState::Closed, None, fallback_last_failure_unix_ms),
        };
        Ok(TallySessionSnapshot {
            session_id: self.session_id.clone(),
            canonical_endpoint: self.endpoint.as_str().to_string(),
            issued_requests: self.sequence.load(Ordering::Relaxed),
            active_requests: active_request_ids.len(),
            active_request_ids,
            consecutive_failures,
            circuit_state,
            circuit_retry_after_unix_ms,
            last_success_unix_ms,
            last_failure_unix_ms,
            cached_capability_observed_at_unix_ms,
        })
    }
}

struct RuntimeRequest {
    session: Arc<TallySession>,
    request_id: String,
    cancellation: CancellationToken,
}

struct OrdinaryReadLease {
    session: Arc<TallySession>,
}

impl Drop for OrdinaryReadLease {
    fn drop(&mut self) {
        self.session
            .active_ordinary_reads
            .fetch_sub(1, Ordering::AcqRel);
    }
}

impl Drop for RuntimeRequest {
    fn drop(&mut self) {
        if let Ok(mut requests) = self.session.active_requests.lock() {
            requests.remove(&self.request_id);
        }
    }
}

struct SessionSlot {
    session: Arc<TallySession>,
    last_used: Instant,
}

#[derive(Clone)]
pub struct TallyRuntime {
    sessions: Arc<Mutex<HashMap<EndpointKey, SessionSlot>>>,
    control: PortableReadRuntime,
    /// The per-port wire lock every session's client gates its sends on
    /// (`endpoint_wire`).
    wire: WireGateConfig,
    /// The desktop app's Terms-of-Use acceptance. `None` is a runtime that answers to no gate of
    /// this kind: the MCP server (which has its own, `agent/terms`) and the tests. The desktop app
    /// builds its runtime with [`TallyRuntime::desktop`], which refuses every send until the terms
    /// are accepted (bridge#1106).
    terms: Option<Arc<crate::desktop_terms::DesktopTerms>>,
    #[cfg(test)]
    transport_policy: Option<bridge_tally_transport::TransportPolicy>,
}

/// Opaque, owner-bound authority over one fresh reviewed probe.
///
/// The lease keeps the endpoint session alive and releases the reservation on
/// every unwind/abort/early-return path unless it was explicitly consumed or
/// atomically replaced. Drop never touches a different or newer review.
pub struct CachedProbeReservation {
    session: Arc<TallySession>,
    review_id: String,
    observed_at_unix_ms: i64,
    result: TallyProbeResult,
    armed: bool,
}

impl CachedProbeReservation {
    pub fn observed_at_unix_ms(&self) -> i64 {
        self.observed_at_unix_ms
    }

    pub fn result(&self) -> &TallyProbeResult {
        &self.result
    }

    pub fn release(&mut self) -> anyhow::Result<bool> {
        self.finish(false)
    }

    pub fn consume(&mut self) -> anyhow::Result<bool> {
        self.finish(true)
    }

    fn finish(&mut self, consume: bool) -> anyhow::Result<bool> {
        if !self.armed {
            return Ok(false);
        }
        let mut cache = self
            .session
            .cached_probe
            .write()
            .map_err(|_| anyhow::anyhow!("Tally capability cache is unavailable"))?;
        let is_reserved_match = cache
            .as_ref()
            .is_some_and(|probe| probe.review_id == self.review_id && probe.reserved);
        if !is_reserved_match {
            self.armed = false;
            return Ok(false);
        }
        if consume {
            cache.take();
        } else if let Some(probe) = cache.as_mut() {
            probe.reserved = false;
        }
        self.armed = false;
        Ok(true)
    }
}

impl Drop for CachedProbeReservation {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

/// Tests build their runtimes with `default()`; production code names which kind it wants, so a
/// rebuilt desktop runtime cannot come back without its gate.
#[cfg(test)]
impl Default for TallyRuntime {
    fn default() -> Self {
        Self::ungated()
    }
}

/// The refusal a [`TallyRuntime`] returns, before any request is queued, while the desktop app's
/// terms are not accepted. `code` is `terms_not_accepted` or `terms_record_unavailable`.
#[derive(Debug)]
pub(crate) struct TermsRefusal {
    pub(crate) code: &'static str,
}

impl std::fmt::Display for TermsRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the Terms of Use are not accepted ({})", self.code)
    }
}

impl std::error::Error for TermsRefusal {}

fn apply_scoped_standard_identity(result: &mut TallyProbeResult, company: TallyCompany) {
    result.companies = vec![company];
    for feature in [
        bridge_tally_core::CapabilityFeatureId::LoadedCompanies,
        bridge_tally_core::CapabilityFeatureId::StableCompanyIdentity,
    ] {
        result.profile.features.insert(
            feature,
            bridge_tally_core::CapabilityEvidence {
                state: bridge_tally_core::CapabilityState::Supported,
                confidence: bridge_tally_core::EvidenceConfidence::Observed,
                safe_reason_code: Some("scoped_standard_identity_observed".to_string()),
            },
        );
    }
    result.profile.transports.insert(
        bridge_tally_core::TransportId::XmlHttp,
        bridge_tally_core::CapabilityEvidence {
            state: bridge_tally_core::CapabilityState::Supported,
            confidence: bridge_tally_core::EvidenceConfidence::Observed,
            safe_reason_code: Some("standard_ledger_identity_profile_observed".to_string()),
        },
    );
}

impl TallyRuntime {
    /// A runtime with no desktop terms gate: the MCP server's (its own gate refuses first) and
    /// the tests'.
    pub(crate) fn ungated() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
            control: PortableReadRuntime::default(),
            wire: WireGateConfig::default(),
            terms: None,
            #[cfg(test)]
            transport_policy: None,
        }
    }

    /// The desktop app's runtime: every send refuses until `terms` says the Terms of Use are
    /// accepted.
    pub(crate) fn desktop(terms: Arc<crate::desktop_terms::DesktopTerms>) -> Self {
        Self {
            terms: Some(terms),
            ..Self::ungated()
        }
    }

    #[cfg(test)]
    pub(crate) fn with_transport_policy(policy: bridge_tally_transport::TransportPolicy) -> Self {
        Self {
            transport_policy: Some(policy),
            ..Self::default()
        }
    }

    /// Share `wire`'s root (another runtime's, or a test's), or shorten its
    /// retry bound. Only before the first request: a session keeps the gate it
    /// was built with.
    #[cfg(test)]
    pub(crate) fn with_wire_gate_config(mut self, wire: WireGateConfig) -> Self {
        self.wire = wire;
        self
    }

    pub(crate) fn wire_gate_config(&self) -> &WireGateConfig {
        &self.wire
    }

    fn session(&self, config: TallyConfig) -> anyhow::Result<Arc<TallySession>> {
        // First, before the session cache: every send of the desktop app obtains its client here,
        // so while the terms are not accepted nothing reaches Tally (bridge#1106).
        if let Some(code) = self.terms.as_ref().and_then(|terms| terms.refusal()) {
            return Err(TermsRefusal { code }.into());
        }
        let endpoint = EndpointKey::from_config(&config)?;
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally runtime session registry is unavailable"))?;
        if let Some(slot) = sessions.get_mut(&endpoint) {
            slot.last_used = Instant::now();
            return Ok(Arc::clone(&slot.session));
        }
        if sessions.len() >= MAX_ENDPOINT_SESSIONS {
            let inactive_oldest =
                sessions
                    .iter()
                    .filter(|(_, slot)| {
                        Arc::strong_count(&slot.session) == 1
                            && slot.session.cached_probe.read().is_ok_and(|cache| {
                                !cache.as_ref().is_some_and(|probe| probe.reserved)
                            })
                    })
                    .min_by_key(|(_, slot)| slot.last_used)
                    .map(|(key, _)| key.clone());
            if let Some(key) = inactive_oldest {
                sessions.remove(&key);
            } else {
                anyhow::bail!("Tally runtime endpoint-session limit is in use");
            }
        }
        #[cfg(test)]
        let session = Arc::new(match self.transport_policy {
            Some(policy) => {
                TallySession::with_transport_policy(endpoint.clone(), config, policy, &self.wire)?
            }
            None => TallySession::new(endpoint.clone(), config, &self.wire)?,
        });
        #[cfg(not(test))]
        let session = Arc::new(TallySession::new(endpoint.clone(), config, &self.wire)?);
        sessions.insert(
            endpoint,
            SessionSlot {
                session: Arc::clone(&session),
                last_used: Instant::now(),
            },
        );
        Ok(session)
    }

    async fn execute<T, F, Fut>(
        &self,
        config: TallyConfig,
        retry: ReadRetryPolicy,
        operation: F,
    ) -> anyhow::Result<T>
    where
        F: FnMut(TallyClient) -> Fut,
        Fut: Future<Output = anyhow::Result<T>>,
    {
        self.execute_cancellable(config, None, retry, operation)
            .await
    }

    async fn execute_cancellable<T, F, Fut>(
        &self,
        config: TallyConfig,
        external_cancellation: Option<CancellationToken>,
        retry: ReadRetryPolicy,
        mut operation: F,
    ) -> anyhow::Result<T>
    where
        F: FnMut(TallyClient) -> Fut,
        Fut: Future<Output = anyhow::Result<T>>,
    {
        // A withdrawn agent tool call stops here, before this operation is
        // queued, so nothing further is sent. The one exception is the queued
        // post's reads before its intent, which stop between requests (#778).
        if TOOL_CANCELLATION
            .try_with(CancellationToken::is_cancelled)
            .unwrap_or(false)
        {
            return Err(ToolCancelled.into());
        }
        let session = self.session(config)?;
        let request = session.begin_request()?;
        // One wire-lock wait budget (#697 item (a)) for every send of every
        // attempt below, shared with every other runtime operation of the
        // enclosing tool call or desktop command when it scoped one.
        let fresh = || WireWaitBudget::new(self.wire.retry().total());
        let budget = OPERATION_WIRE_BUDGET
            .try_with(|shared| shared.get_or_init(fresh).clone())
            .unwrap_or_else(|_| fresh());
        let client = session.client.for_operation(budget);
        let endpoint = EndpointIdentity::new(session.endpoint.as_str().to_string())
            .map_err(anyhow::Error::new)?;
        let effective_cancellation = request.cancellation.child_token();
        let external_watcher = external_cancellation.map(|external| {
            let effective_cancellation = effective_cancellation.clone();
            tokio::spawn(async move {
                external.cancelled().await;
                effective_cancellation.cancel();
            })
        });
        let result = self
            .control
            .execute_read(endpoint, retry, effective_cancellation, move |_| {
                let future = operation(client.clone());
                async move {
                    match future.await {
                        Ok(value) => ReadAttempt::Success { value },
                        Err(error) => ReadAttempt::Failure {
                            class: classify_failure(&error),
                            error,
                        },
                    }
                }
            })
            .await;
        if let Some(watcher) = external_watcher {
            watcher.abort();
        }
        let health_outcome = match &result {
            Ok(_) => HealthOutcome::TransportSuccess,
            Err(ReadExecutionError::Attempt(error)) => classify_error(error),
            Err(ReadExecutionError::Cancelled) => HealthOutcome::Cancelled,
            Err(
                ReadExecutionError::QueueDeadline
                | ReadExecutionError::CircuitRejected { .. }
                | ReadExecutionError::EndpointSessionLimit,
            ) => HealthOutcome::ApplicationRejected,
        };
        session.record_result(health_outcome);
        result.map_err(map_execution_error)
    }

    pub async fn probe_with_observation(
        &self,
        config: TallyConfig,
    ) -> anyhow::Result<(String, i64, TallyProbeResult)> {
        self.probe_with_wire_observation(config)
            .await
            .map(|(review, at, result, _)| (review, at, result))
    }

    pub(crate) async fn probe_with_wire_evidence(
        &self,
        config: TallyConfig,
    ) -> anyhow::Result<(TallyProbeResult, RuntimeReadEvidence)> {
        self.probe_with_wire_observation(config)
            .await
            .map(|(_, _, result, evidence)| (result, evidence))
    }

    async fn probe_with_wire_observation(
        &self,
        config: TallyConfig,
    ) -> anyhow::Result<(String, i64, TallyProbeResult, RuntimeReadEvidence)> {
        let _lease = self.begin_ordinary_read(&config)?;
        let session = self.session(config.clone())?;
        let (result, evidence) = self
            .execute(
                config,
                ReadRetryPolicy::SINGLE_ATTEMPT,
                |client| async move { client.probe_with_wire_evidence().await },
            )
            .await?;
        let observed_at_unix_ms = chrono::Utc::now().timestamp_millis();
        let review_id = uuid::Uuid::new_v4().to_string();
        let mut cache = session.cached_probe.write().map_err(|_| {
            with_read_evidence(
                anyhow::anyhow!("Tally capability cache is unavailable"),
                evidence.clone(),
            )
        })?;
        if cache.as_ref().is_some_and(|probe| probe.reserved) {
            return Err(with_read_evidence(
                anyhow::anyhow!("Tally reviewed setup save is in progress"),
                evidence,
            ));
        }
        *cache = Some(CachedProbe {
            review_id: review_id.clone(),
            observed_at_unix_ms,
            freshness_origin_unix_ms: observed_at_unix_ms,
            result: result.clone(),
            reserved: false,
        });
        Ok((review_id, observed_at_unix_ms, result, evidence))
    }

    /// Establishes one setup-review candidate only after the direct listing is
    /// re-read and a separate shaped standard ledger collection confirms its
    /// computed name/GUID context. This never upgrades the direct listing
    /// itself into evidence.
    pub async fn bootstrap_direct_company_with_observation(
        &self,
        config: TallyConfig,
        candidate_name: String,
    ) -> anyhow::Result<(String, i64, TallyProbeResult)> {
        let _lease = self.begin_ordinary_read(&config)?;
        let session = self.session(config.clone())?;
        let mut result = self
            .execute(
                config.clone(),
                ReadRetryPolicy::SINGLE_ATTEMPT,
                |client| async move { client.probe().await },
            )
            .await?;
        if !result.companies.is_empty() {
            anyhow::bail!("Tally direct company bootstrap was not required");
        }
        let company = self
            .execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
                let candidate_name = candidate_name.clone();
                async move { client.bootstrap_direct_company(&candidate_name).await }
            })
            .await?;
        apply_scoped_standard_identity(&mut result, company);
        let observed_at_unix_ms = chrono::Utc::now().timestamp_millis();
        let review_id = uuid::Uuid::new_v4().to_string();
        let mut cache = session
            .cached_probe
            .write()
            .map_err(|_| anyhow::anyhow!("Tally capability cache is unavailable"))?;
        if cache.as_ref().is_some_and(|probe| probe.reserved) {
            anyhow::bail!("Tally reviewed setup save is in progress");
        }
        *cache = Some(CachedProbe {
            review_id: review_id.clone(),
            observed_at_unix_ms,
            freshness_origin_unix_ms: observed_at_unix_ms,
            result: result.clone(),
            reserved: false,
        });
        Ok((review_id, observed_at_unix_ms, result))
    }

    /// Observe the endpoint for snapshot admission without creating or replacing
    /// an interactive setup review. Snapshot start and end probes are lifecycle
    /// evidence, not user-reviewed setup state, so they must remain uncached.
    pub(crate) async fn snapshot_probe_with_observation(
        &self,
        config: TallyConfig,
        expected_company_name: &str,
    ) -> anyhow::Result<(i64, TallyProbeResult)> {
        let _lease = self.begin_ordinary_read(&config)?;
        let mut result = self
            .execute(
                config.clone(),
                ReadRetryPolicy::SINGLE_ATTEMPT,
                |client| async move { client.probe().await },
            )
            .await?;
        if result.companies.is_empty() {
            let expected_company_name = expected_company_name.to_string();
            let company = self
                .execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
                    let expected_company_name = expected_company_name.clone();
                    async move {
                        client
                            .bootstrap_direct_company(&expected_company_name)
                            .await
                    }
                })
                .await?;
            apply_scoped_standard_identity(&mut result, company);
        }
        Ok((chrono::Utc::now().timestamp_millis(), result))
    }

    pub async fn fetch_companies(&self, config: TallyConfig) -> anyhow::Result<Vec<TallyCompany>> {
        let _lease = self.begin_ordinary_read(&config)?;
        self.execute(
            config,
            ReadRetryPolicy::transient_default(),
            |client| async move { client.fetch_companies().await },
        )
        .await
    }

    /// Reads the documented company collection and retains evidence for the
    /// exact raw response bytes used to produce the parsed company list. As in
    /// the shared retry runtime, only the terminal attempt contributes evidence.
    pub async fn fetch_agent_companies(
        &self,
        config: TallyConfig,
    ) -> anyhow::Result<AgentCompanyList> {
        let _lease = self.begin_ordinary_read(&config)?;
        self.execute(
            config,
            ReadRetryPolicy::transient_default(),
            |client| async move {
                let request = ReadOnlyProfile::CompanyListV2.render();
                let (body, encoded_bytes, encoded_sha256) = client
                    .fetch_native_report_paired_with_evidence(request.clone())
                    .await?;
                let evidence =
                    RuntimeReadEvidence::paired(&request, encoded_sha256.clone(), encoded_bytes);
                agent_company_list_from_response(body, encoded_bytes, encoded_sha256)
                    .map_err(|error| with_read_evidence(error, evidence))
            },
        )
        .await
    }

    /// Reads the BOOKSFROM-pinned ledger export and retains the paired wire
    /// evidence used by agent-visible ledger responses, also returning the
    /// `SVFROMDATE` the export was pinned to (the admitted BOOKSFROM). Each ledger's
    /// `OPENINGBALANCE` is the opening at that date (TALLY_PROTOCOL_REFERENCE
    /// §5.5), which on a multi-year book is not the current year's opening.
    ///
    /// The listing also carries the book extent the export was read under, so
    /// a caller can tell later whether the book has moved since (#630).
    pub(crate) async fn fetch_ledgers_with_opening_as_of_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
    ) -> anyhow::Result<LedgerListing> {
        self.fetch_ledger_opening_with_evidence(
            config,
            identity,
            None,
            false,
            SeveralCurrencyOpening::Refused,
            // Sent once, as the movement catalogue is: a catalogue that outlived
            // its deadline is abandoned, and sending it again queues more work
            // behind a gateway still building the response (#485, #937).
            ReadRetryPolicy::SINGLE_ATTEMPT,
        )
        .await
        .map(|read| read.listing)
    }

    /// As `fetch_ledgers_with_opening_as_of_evidence`, also reading the group
    /// collection once, paired, inside the same identity and book-extent
    /// bracket, so every ledger's `PARENT` resolves against groups from the
    /// same unchanged book. This is the group request outstandings already
    /// sends; its size follows the book's group count, not its ledger count.
    pub(crate) async fn fetch_ledgers_and_groups_with_opening_as_of_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
    ) -> anyhow::Result<(LedgerListing, Vec<bridge_tally_protocol::TallyNamedMaster>)> {
        let read = self
            .fetch_ledger_opening_with_evidence(
                config,
                identity,
                None,
                true,
                SeveralCurrencyOpening::Refused,
                // Sent once, as above (#485, #937).
                ReadRetryPolicy::SINGLE_ATTEMPT,
            )
            .await?;
        let Some(groups) = read.groups else {
            unreachable!("a ledger read asked for groups returns them or an error");
        };
        Ok((read.listing, groups))
    }

    /// Reads the native period opening at `from`, retaining the existing paired
    /// wire, company identity and book-extent checks. TALLY_PROTOCOL_REFERENCE
    /// section 5.5 records the observed account-dependent period semantics;
    /// callers must not treat every native opening as a running balance.
    pub async fn fetch_ledger_opening_at_with_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        from: TallyDate,
    ) -> anyhow::Result<(Vec<TallyLedger>, RuntimeReadEvidence)> {
        // A named ledger's opening and movement carry no currency either, so a
        // book with several Currency masters, or whose one master is not INR,
        // is refused before any ledger or voucher read (bridge#716). Telling a
        // rupee ledger from a foreign one there needs each ledger's
        // CURRENCYNAME, which this export does not fetch.
        self.fetch_ledger_opening_with_evidence(
            config,
            identity,
            Some(from),
            false,
            SeveralCurrencyOpening::Refused,
            // Sent once. A catalogue that outlived its deadline is abandoned, and
            // sending it again queues more work behind a gateway still building
            // the response: agent voucher reads take the same rule (#485, #937).
            ReadRetryPolicy::SINGLE_ATTEMPT,
        )
        .await
        .map(|read| (read.listing.ledgers, read.listing.evidence))
    }

    /// `ledger_movement`'s opening read at `from`. As
    /// [`Self::fetch_ledger_opening_at_with_evidence`], except that a book with
    /// several Currency masters is admitted when `from` is the book's first
    /// day and Tally identifies an INR base among them (#683, §8.2n). A later
    /// `from` still refuses as `company_several_currency_masters`, before any
    /// ledger request.
    pub(crate) async fn fetch_movement_ledger_opening_at(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        from: TallyDate,
    ) -> anyhow::Result<MovementLedgerOpening> {
        self.fetch_ledger_opening_with_evidence(
            config,
            identity,
            Some(from),
            false,
            SeveralCurrencyOpening::AtFirstDay,
            // Sent once, as above (#485, #937).
            ReadRetryPolicy::SINGLE_ATTEMPT,
        )
        .await
        .map(|read| MovementLedgerOpening {
            ledgers: read.listing.ledgers,
            extent: read.listing.extent,
            several_currency: read.several_currency,
            evidence: read.listing.evidence,
        })
    }

    async fn fetch_ledger_opening_with_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        opening_date: Option<TallyDate>,
        read_groups: bool,
        several_currency: SeveralCurrencyOpening,
        retry: ReadRetryPolicy,
    ) -> anyhow::Result<LedgerOpeningRead> {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        self.execute(
            config,
            // The caller's: a movement sends its catalogue once (#485, #937).
            retry,
            move |client| {
                let identity = identity.clone();
                let opening_date = opening_date.clone();
                async move {
                    let mut evidence = RuntimeReadEvidence::empty();
                    let result = async {
                        // A prior status call is not admission: the gateway's current
                        // licence mode can differ from the cached observation.
                        let (boundary_profile, opening_evidence) =
                            observe_read_boundary(&client).await?;
                        evidence = opening_evidence;
                        bracket_verified_company_identity(&client, &identity).await?;
                        let opening_extent = client.fetch_company_book_extent(&identity).await?;
                        // A bare opening balance names no currency, so a
                        // book with several Currency masters is refused
                        // before any ledger request (bridge#714). A foreign
                        // ledger's non-zero bare opening is UNOBSERVED; the
                        // captured book's dollar openings are 0.00.
                        let request = render_company_currency_request(identity.company_name());
                        let (body, encoded_bytes, encoded_sha256) = client
                            .fetch_native_report_paired(request.clone())
                            .await?
                            .require_stable(PairedReadValidationError::CurrencyMaster)?;
                        evidence = evidence.clone().combine(RuntimeReadEvidence::paired(
                            &request,
                            encoded_sha256,
                            encoded_bytes,
                        ));
                        // A single master that is not INR is refused too: its
                        // figures would come back as bare numbers with nothing
                        // naming the currency (bridge#716), as `admit_inr`
                        // refuses for the other monetary reads.
                        let currency = parse_company_currency(&body)?;
                        let refusal = match (currency.currency_count, currency.is_inr) {
                            (1, true) => None,
                            (0, _) => Some("company_currency_probe_failed"),
                            (1, false) => Some("company_base_currency_not_inr"),
                            // Several masters: admitted for the movement read at
                            // the book's first day only (#683, §8.2n), checked
                            // before anything more is sent.
                            _ if several_currency == SeveralCurrencyOpening::AtFirstDay
                                && opening_date.as_ref() == Some(opening_extent.books_from()) =>
                            {
                                None
                            }
                            _ => Some("company_several_currency_masters"),
                        };
                        if let Some(code) = refusal {
                            return Err(anyhow::Error::new(CurrencyAdmissionRefusal(code)));
                        }
                        let mut first_day = if currency.currency_count > 1 {
                            let masters = parse_currency_master_list(&body)?;
                            let identified = identify_base_among_several(
                                &client,
                                &identity,
                                &mut evidence,
                                masters,
                            )
                            .await?
                            .ok_or(CurrencyAdmissionRefusal(
                                "company_base_currency_undetermined",
                            ))?;
                            if !identified.is_inr() {
                                return Err(anyhow::Error::new(CurrencyAdmissionRefusal(
                                    "company_base_currency_not_inr",
                                )));
                            }
                            let first_day = opening_date.as_ref().and_then(|from| {
                                SeveralCurrencyFirstDay::at(
                                    opening_extent.books_from(),
                                    from,
                                    &identified,
                                )
                            });
                            Some(first_day.ok_or(CurrencyAdmissionRefusal(
                                "company_several_currency_masters",
                            ))?)
                        } else {
                            None
                        };
                        let period = ledger_opening_period(
                            boundary_profile,
                            opening_extent.books_from(),
                            opening_extent.last_voucher_date(),
                            opening_date.as_ref(),
                        )
                        .map_err(OpeningBoundaryObservationError::Period)?;
                        let request =
                            render_native_ledger_export_request(identity.company_name(), &period);
                        let paired = client.fetch_native_report_paired(request.clone()).await?;
                        let (body, encoded_bytes, encoded_sha256) = paired
                            .require_stable(PairedReadValidationError::NativeLedgerCollection)?;
                        evidence = evidence.clone().combine(RuntimeReadEvidence::paired(
                            &request,
                            encoded_sha256,
                            encoded_bytes,
                        ));
                        let ledgers = admit_native_ledger_opening_rows_as(
                            &body,
                            identity.company_guid(),
                            if first_day.is_some() {
                                SeveralCurrencyOpening::AtFirstDay
                            } else {
                                SeveralCurrencyOpening::Refused
                            },
                        )?;
                        // Rule 3 (#683): a composite opening sets its ledger
                        // aside; the parse kept no other non-decimal.
                        if let Some(first_day) = first_day.as_mut() {
                            first_day.composite_openings = composite_opening_names(&ledgers);
                        }
                        let groups = if read_groups {
                            let request =
                                render_native_group_snapshot_request(identity.company_name());
                            let paired = client.fetch_native_report_paired(request.clone()).await?;
                            let (body, encoded_bytes, encoded_sha256) = paired
                                .require_stable(PairedReadValidationError::NativeLedgerGroup)?;
                            evidence = evidence.clone().combine(RuntimeReadEvidence::paired(
                                &request,
                                encoded_sha256,
                                encoded_bytes,
                            ));
                            Some(parse_native_group_snapshot(&body, identity.company_guid())?)
                        } else {
                            None
                        };
                        let closing_extent = client.fetch_company_book_extent(&identity).await?;
                        if closing_extent != opening_extent {
                            return Err(anyhow::Error::new(
                                PairedReadValidationError::NativeLedgerExtent,
                            ));
                        }
                        bracket_verified_company_identity(&client, &identity).await?;
                        let closing_evidence =
                            confirm_read_boundary(&client, boundary_profile).await?;
                        evidence = evidence.clone().combine(closing_evidence);
                        Ok(LedgerOpeningRead {
                            listing: LedgerListing {
                                ledgers,
                                opening_as_of: period.from().clone(),
                                extent: opening_extent,
                                evidence: evidence.clone(),
                            },
                            groups,
                            several_currency: first_day,
                        })
                    }
                    .await;
                    result.map_err(|error| with_read_evidence(error, evidence))
                }
            },
        )
        .await
    }

    pub(crate) async fn fetch_party_ledger_master_source(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        currency_assertion: PartyLedgerMasterCurrencyAssertion,
        basis: BalanceDateBasis,
        read: ComplianceRead,
    ) -> anyhow::Result<PartyLedgerMasterSource> {
        self.fetch_party_ledger_master_source_with_evidence(
            config,
            identity,
            currency_assertion,
            basis,
            read,
        )
        .await
        .map(|(source, _)| source)
    }

    async fn fetch_party_ledger_master_source_with_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        currency_assertion: PartyLedgerMasterCurrencyAssertion,
        basis: BalanceDateBasis,
        read: ComplianceRead,
    ) -> anyhow::Result<(PartyLedgerMasterSource, RuntimeReadEvidence)> {
        self.fetch_scoped_party_ledger_master_source(
            config,
            identity,
            currency_assertion,
            basis,
            ComplianceScope::Book(read),
        )
        .await
    }

    async fn fetch_scoped_party_ledger_master_source(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        currency_assertion: PartyLedgerMasterCurrencyAssertion,
        basis: BalanceDateBasis,
        scope: ComplianceScope,
    ) -> anyhow::Result<(PartyLedgerMasterSource, RuntimeReadEvidence)> {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let identity = identity.clone();
            let currency_assertion = currency_assertion.clone();
            let basis = basis.clone();
            let scope = scope.clone();
            async move {
                read_party_ledger_master_source(
                    &client,
                    &identity,
                    currency_assertion,
                    &basis,
                    &scope,
                )
                .await
            }
        })
        .await
    }

    /// Returns the existing paired, identity-bracketed party ledger source in
    /// a library-safe record form together with its retained response
    /// commitments. Currency admission remains inside the runtime so callers
    /// cannot label an unverified currency as INR or bypass the paired master
    /// read.
    ///
    /// The group collection is returned alongside the records rather than
    /// dropped: `fetch_party_ledger_master_source` already reads it, in the
    /// same company-bracketed triple as the master and balance rows, purely
    /// to let Schedule III classify the party rows it captures. A caller that
    /// needs ledger *ancestry* (ledger_masters' compliance path) can now
    /// build a `GroupIndex` from this without any additional Tally read.
    pub(crate) async fn fetch_agent_party_ledger_masters_with_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        today: TallyDate,
        read: ComplianceRead,
    ) -> anyhow::Result<PartyLedgerMasterListing> {
        self.fetch_scoped_agent_party_ledger_masters(
            config,
            identity,
            today,
            ComplianceScope::Book(read),
        )
        .await
    }

    /// The same read of only `ledgers`, with the groups whole (#1331).
    pub(crate) async fn fetch_named_ledger_masters_with_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        today: TallyDate,
        ledgers: bridge_tally_protocol::ledger_guid_part::LedgerGuidPart,
    ) -> anyhow::Result<PartyLedgerMasterListing> {
        self.fetch_scoped_agent_party_ledger_masters(
            config,
            identity,
            today,
            ComplianceScope::Ledgers(ledgers),
        )
        .await
    }

    async fn fetch_scoped_agent_party_ledger_masters(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        today: TallyDate,
        scope: ComplianceScope,
    ) -> anyhow::Result<PartyLedgerMasterListing> {
        // The classified read admits a book with several Currency masters
        // when Tally identifies an INR base (bridge#551); the source then
        // leaves foreign ledgers out by name.
        let currency_read = self
            .detect_classified_base_currency_with_extent(config.clone(), identity)
            .await?;
        let assertion = admitted_listing_assertion(&currency_read)?;
        let (source, source_evidence) = self
            .fetch_scoped_party_ledger_master_source(
                config,
                identity,
                assertion,
                BalanceDateBasis::HostToday(today),
                scope,
            )
            .await
            .map_err(|error| with_read_evidence(error, currency_read.evidence()))?;
        Ok(party_ledger_listing(
            &currency_read,
            source,
            source_evidence,
        ))
    }

    /// The company's book extent, paired, inside the identity bracket: the one
    /// request a continuation page of a ledger listing sends before it is
    /// served from the snapshot its first page read (#630). The evidence is
    /// the extent pair's, which is all a page served from a snapshot reads.
    pub(crate) async fn fetch_listing_extent(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
    ) -> anyhow::Result<(CompanyBookExtent, RuntimeReadEvidence)> {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        self.execute(
            config,
            ReadRetryPolicy::transient_default(),
            move |client| {
                let identity = identity.clone();
                async move {
                    let mut evidence = RuntimeReadEvidence::empty();
                    let read = async {
                        bracket_verified_company_identity(&client, &identity).await?;
                        let extent = client
                            .fetch_company_book_extent_with_evidence(&identity, &mut evidence)
                            .await?;
                        bracket_verified_company_identity(&client, &identity).await?;
                        Ok(extent)
                    }
                    .await;
                    match read {
                        Ok(extent) => Ok((extent, evidence)),
                        Err(error) => Err(with_read_evidence(error, evidence)),
                    }
                }
            },
        )
        .await
    }

    /// Retain the actual request body commitments alongside their paired
    /// source responses, and include the currency observation that admitted them.
    fn party_ledger_master_source_evidence(
        source: &PartyLedgerMasterSource,
        currency_evidence: RuntimeReadEvidence,
    ) -> RuntimeReadEvidence {
        currency_evidence.combine(RuntimeReadEvidence {
            request_sha256: source.request_sha256.clone(),
            response_sha256: sha256_hex(
                format!(
                    "{}:{}:{}",
                    source.master_response_sha256,
                    source.balance_response_sha256,
                    source.group_response_sha256,
                )
                .as_bytes(),
            ),
            bytes: source
                .master_response_bytes
                .saturating_add(source.balance_response_bytes)
                .saturating_add(source.group_response_bytes)
                .saturating_mul(2),
        })
    }

    /// Dispatches a read-only adapter request through the same serialized,
    /// identity-bracketed runtime used by the product read paths.  The caller
    /// owns parsing the documented response shape; it cannot bypass the
    /// loopback policy, queue, or complete company-tuple witness.
    pub(crate) async fn fetch_agent_read(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        request: super::agent_read_request::AgentReadRequest,
    ) -> anyhow::Result<AgentRead> {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let identity = identity.clone();
            let request = request.clone();
            async move {
                fetch_admitted_agent_read(&client, &identity, request)
                    .await
                    .map(|(read, _)| read)
            }
        })
        .await
    }

    /// One audit_read part: a single attempt, bracketed by the complete company
    /// identity, whose response entity is kept byte-for-byte.
    ///
    /// Nothing partial is ever returned. A part that may have left Tally working
    /// owes the drain on the endpoint's wire record, which every later post to
    /// that port meets first, from any process.
    ///
    /// What this does not do, and a caller must:
    /// - It proves nothing about the state of the book between the brackets
    ///   (see [`AuditPart`]).
    /// - A part whose window Education would not honour is refused as
    ///   `EducationBoundary`. An admitted part reports the stricter
    ///   `boundary_profile` its brackets saw; a caller reading a window in parts
    ///   must carry Education forward once seen and plan every later part on
    ///   days Education honours.
    /// - It checks the export status and the company the request names, not
    ///   the rows; admitting the rows is the caller's. The company binding
    ///   covers the `SVCURRENTCOMPANY` static variable only: TDL embedded in a
    ///   request is not proven unable to change which company Tally reads, so
    ///   requests must come from Bridge's pinned profiles.
    pub(crate) async fn fetch_audit_part(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        request: super::agent_read_request::AgentReadRequest,
        shape: AuditPartShape,
    ) -> Result<AuditPart, AuditPartFailure> {
        if !request_scopes_company(&request.clone().into_xml(), identity.display_name()) {
            return Err(AuditPartFailure::new(
                AuditPartFailureKind::RequestNotCompanyScoped,
            ));
        }
        let _lease = self
            .begin_ordinary_read(&config)
            .map_err(|error| classify_audit_part_failure(&error))?;
        let identity = identity.clone();
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let identity = identity.clone();
            let request = request.clone();
            async move { fetch_admitted_audit_part(&client, &identity, request, shape).await }
        })
        .await
        .map_err(|error| classify_audit_part_failure(&error))
    }

    /// One approved mutation through the shared endpoint queue. The durable
    /// intent is committed after identity admission and before any import bytes.
    /// Unlike paired reads, an import must never be repeated automatically.
    /// What the admission recheck returns is handed to `before_dispatch` by
    /// value, so the intent records what the recheck saw; a value never spent
    /// is dropped in the same execution.
    pub(crate) async fn post_approved_import<A, F, R, L>(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        request: super::approved_import::ApprovedImport,
        recheck_admission: A,
        before_dispatch: F,
    ) -> anyhow::Result<ApprovedImportDispatch>
    where
        A: Fn(super::approved_import::QueuedAdmission<'_>) -> anyhow::Result<R>,
        F: Fn(R) -> Result<L, super::approved_import::BeforeDispatchError>,
        L: super::approved_import::DispatchLicense,
    {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        // The calling tool's withdrawal, when it can be withdrawn (#778).
        let withdrawal = TOOL_CANCELLATION.try_with(Clone::clone).ok();
        self.execute(
            config,
            ReadRetryPolicy::SINGLE_ATTEMPT,
            |client| {
                let identity = identity.clone();
                let request = request.clone();
                // Every read before the intent goes through `reads`: a
                // withdrawn call finishes the read in flight and starts no
                // other (#778). The POST keeps `client`, so nothing gated can
                // stand between the intent and its send.
                let reads = match &withdrawal {
                    Some(token) => client.withdrawable(token.clone()),
                    None => client.clone(),
                };
                let xml = request.xml().to_string();
                let recheck_admission = &recheck_admission;
                let before_dispatch = &before_dispatch;
                async move {
                    // Every queue read and the admission recheck run in this block,
                    // before the durable intent and the POST (#656). Its error is
                    // marked as refused before the intent; nothing that records
                    // the intent or sends may move into it
                    // (`tests/approval_seam_gate.rs` holds it to that).
                    let (admission_evidence, before_marks, rechecked) = async {
                        // A master post is for the company it was rendered for: the
                        // request names it, and the identity brackets check this one.
                        // A mismatch is a wiring fault, refused before any request.
                        if let super::approved_import::ApprovedKind::Masters(masters) = &request.kind {
                            let consistent = match masters.writes() {
                                super::approved_import::AdmittedWrites::Ledgers(ledgers) => {
                                    ledgers.company() == &identity
                                }
                                super::approved_import::AdmittedWrites::StockItem(stock) => {
                                    stock.company() == &identity
                                }
                            };
                            if !consistent {
                                return Err(anyhow::Error::from(
                                    super::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent,
                                ));
                            }
                        }
                        // Admit the initial observed product/mode and company scope before
                        // any queued monetary source read. Those observations can become
                        // stale during queued source reads, so the same admission is
                        // repeated after the catalogue, before the final absence reads.
                        let (opening_profile, opening_mode_evidence) =
                            observe_read_boundary(&reads).await?;
                        let (opening_companies, opening_company_evidence) = reads
                            .fetch_companies_with_wire_evidence()
                            .await
                            .map_err(|error| {
                                with_read_evidence(error, opening_mode_evidence.clone())
                            })?;
                        let admission_evidence =
                            opening_mode_evidence.combine(opening_company_evidence);
                        admit_company_identity(&opening_companies, &identity)
                            .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                        super::approved_import::require_unique_company_scope(
                            &opening_companies,
                            &identity,
                        )
                        .map_err(|error| {
                            with_read_evidence(error.into(), admission_evidence.clone())
                        })?;
                        request
                            .require_boundary_profile(opening_profile)
                            .map_err(|error| {
                                with_read_evidence(error.into(), admission_evidence.clone())
                            })?;
                        // Every loaded company's marks as the binding reads begin
                        // (#239). The aim snapshot sent last before the POST must
                        // show the target's master mark unchanged, or a master moved
                        // after the catalogue re-read below. As for the aim read, a
                        // failure is the typed refusal itself: nothing was sent.
                        let binding_marks_xml = request.company_marks_request().into_xml();
                        let binding_marks = reads
                            .post_xml_raw(binding_marks_xml.clone())
                            .await
                            .map_err(|error| {
                                with_read_evidence(
                                    unconfirmed_unless_wire_refused(
                                        error,
                                        super::approved_import::ApprovedImportAdmissionError::MastersUnconfirmed,
                                    ),
                                    admission_evidence.clone(),
                                )
                            })?;
                        let admission_evidence = admission_evidence.combine(RuntimeReadEvidence::single(
                            &binding_marks_xml,
                            binding_marks.encoded_sha256.clone(),
                            binding_marks.encoded_body.len(),
                        ));
                        // What the request kind reads to be admitted, inside the same
                        // identity brackets. A voucher post re-reads the ledger
                        // catalogue, the group tree for a bank voucher, and the
                        // Currency masters. A master post reads the ledger index and
                        // the group index, each twice (the recheck requires the pairs
                        // byte-equal, as it does the voucher absence reads).
                        let (queued_reads, admission_evidence) = match &request.kind {
                            super::approved_import::ApprovedKind::Vouchers(vouchers) => {
                                let (catalogue, catalogue_evidence) = fetch_admitted_agent_read(
                                    &reads,
                                    &identity,
                                    vouchers.ledger_catalogue_request(),
                                )
                                .await
                                .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(catalogue_evidence);
                                // A bank voucher's legs are classified from the ledgers'
                                // parents (in the catalogue above) and the group tree, so
                                // both are re-read here, inside the same identity brackets,
                                // after approval and before the POST.
                                let (groups, admission_evidence) = match vouchers.group_collection_request() {
                                    Some(group_request) => {
                                        let (groups, group_evidence) =
                                            fetch_admitted_agent_read(&reads, &identity, group_request)
                                                .await
                                                .map_err(|error| {
                                                    with_read_evidence(error, admission_evidence.clone())
                                                })?;
                                        (Some(groups), admission_evidence.combine(group_evidence))
                                    }
                                    None => (None, admission_evidence),
                                };
                                // Every post re-reads the company's Currency masters in the
                                // same brackets: it goes only into a book with exactly one
                                // (bridge#551), and one can be added while approval waits.
                                let (currencies, currency_evidence) =
                                    fetch_admitted_agent_read(&reads, &identity, vouchers.currency_request())
                                        .await
                                        .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(currency_evidence);
                                // An invoice's masters (#1337): the reads its admission
                                // makes, sent again here in the same brackets and judged
                                // by that admission's own rule in the recheck below, so a
                                // master that moved while the approval waited is seen
                                // under the lock and not only before it.
                                let (invoice_answers, admission_evidence) = match vouchers.invoice_plan() {
                                    Some(plan) => {
                                        // Boxed: this future would otherwise sit inside the
                                        // post's, whatever the voucher type.
                                        let (answers, invoice_evidence) = Box::pin(read_invoice_plan(
                                            &reads,
                                            &identity,
                                            plan,
                                            &binding_marks.text,
                                            &currencies.body,
                                        ))
                                        .await
                                        .map_err(|error| {
                                            with_read_evidence(error, admission_evidence.clone())
                                        })?;
                                        (Some(Box::new(answers)), admission_evidence.combine(invoice_evidence))
                                    }
                                    None => (None, admission_evidence),
                                };
                                (
                                    QueuedReads::Vouchers {
                                        catalogue: catalogue.body,
                                        groups: groups.map(|groups| groups.body),
                                        currencies: currencies.body,
                                        invoice_answers,
                                    },
                                    admission_evidence,
                                )
                            }
                            super::approved_import::ApprovedKind::Masters(masters) => 'masters: {
                                let admission = match masters.writes() {
                                    super::approved_import::AdmittedWrites::Ledgers(ledgers) => ledgers,
                                    // A stock item's reads, sized at the target's mark in the
                                    // binding marks above, as the standalone recheck sizes them.
                                    super::approved_import::AdmittedWrites::StockItem(admission) => {
                                        let mut evidence = admission_evidence.clone();
                                        // Boxed, as the invoice reads are: this future would
                                        // otherwise sit inside the post's.
                                        let read = Box::pin(masters::read_stock_item_admission(
                                            &reads,
                                            &identity,
                                            &binding_marks.text,
                                            admission.parse_marks(),
                                            &mut evidence,
                                        ))
                                        .await;
                                        let stock_reads =
                                            read.map_err(|error| with_read_evidence(error, evidence.clone()))?;
                                        break 'masters (
                                            QueuedReads::StockItem {
                                                admission,
                                                reads: Box::new(stock_reads),
                                            },
                                            evidence,
                                        );
                                    }
                                };
                                let (ledgers_first, evidence) = fetch_admitted_agent_read(
                                    &reads,
                                    &identity,
                                    admission.ledger_index_request(),
                                )
                                .await
                                .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(evidence);
                                let (ledgers_second, evidence) = fetch_admitted_agent_read(
                                    &reads,
                                    &identity,
                                    admission.ledger_index_request(),
                                )
                                .await
                                .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(evidence);
                                let (groups_first, evidence) = fetch_admitted_agent_read(
                                    &reads,
                                    &identity,
                                    admission.group_index_request(),
                                )
                                .await
                                .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(evidence);
                                let (groups_second, evidence) = fetch_admitted_agent_read(
                                    &reads,
                                    &identity,
                                    admission.group_index_request(),
                                )
                                .await
                                .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(evidence);
                                (
                                    QueuedReads::Masters {
                                        admission,
                                        ledgers_first: ledgers_first.body,
                                        ledgers_second: ledgers_second.body,
                                        groups_first: groups_first.body,
                                        groups_second: groups_second.body,
                                    },
                                    admission_evidence,
                                )
                            }
                        };
                        let (profile, mode_evidence) = observe_read_boundary(&reads)
                            .await
                            .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                        let admission_evidence = admission_evidence.combine(mode_evidence);
                        let (companies, company_evidence) = reads
                            .fetch_companies_with_wire_evidence()
                            .await
                            .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                        let admission_evidence = admission_evidence.combine(company_evidence);
                        admit_company_identity(&companies, &identity)
                            .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                        super::approved_import::require_unique_company_scope(&companies, &identity)
                            .map_err(|error| {
                                with_read_evidence(error.into(), admission_evidence.clone())
                            })?;
                        request.require_boundary_profile(profile).map_err(|error| {
                            with_read_evidence(error.into(), admission_evidence.clone())
                        })?;
                        // Keep duplicate absence as the final source admission. The
                        // helper retains its required identity/health brackets; only
                        // the company-marks snapshot that aims the POST (#574)
                        // follows this verdict, and no profile or catalogue read.
                        let (absence_reads, admission_evidence) = match &request.kind {
                            super::approved_import::ApprovedKind::Vouchers(vouchers) => {
                                let (first_read, first_evidence) = fetch_admitted_agent_read(
                                    &reads,
                                    &identity,
                                    vouchers.verification_request(),
                                )
                                .await
                                .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(first_evidence);
                                let (second_read, second_evidence) = fetch_admitted_agent_read(
                                    &reads,
                                    &identity,
                                    vouchers.verification_request(),
                                )
                                .await
                                .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                                let admission_evidence = admission_evidence.combine(second_evidence);
                                (Some((first_read.body, second_read.body)), admission_evidence)
                            }
                            // The index pairs above are the master post's absence reads.
                            super::approved_import::ApprovedKind::Masters(_) => (None, admission_evidence),
                        };
                        // The last Tally request before the POST (#574): every
                        // loaded company's change marks, one unpaired read. The
                        // import names its company only by name, so the aim is
                        // confirmed on this snapshot, and only local work (the
                        // recheck and the durable intent) follows it.
                        let marks_xml = request.company_marks_request().into_xml();
                        // The typed refusal is the error itself, with the transport
                        // failure as context: a context value is not reachable by
                        // `downcast_ref` on the chain, and a failed read here means
                        // nothing was sent, never an unknown outcome.
                        let before_marks = reads.post_xml_raw(marks_xml.clone()).await.map_err(|error| {
                            with_read_evidence(
                                unconfirmed_unless_wire_refused(
                                    error,
                                    super::approved_import::ApprovedImportAdmissionError::CompanyScopeUnconfirmed,
                                ),
                                admission_evidence.clone(),
                            )
                        })?;
                        let admission_evidence = admission_evidence.combine(RuntimeReadEvidence::single(
                            &marks_xml,
                            before_marks.encoded_sha256.clone(),
                            before_marks.encoded_body.len(),
                        ));
                        // The reads and the request are of one kind by construction; a
                        // pair that is not is a wiring fault, refused as such before the
                        // intent rather than posted.
                        let queued = match (&request.kind, &queued_reads, &absence_reads) {
                            (
                                super::approved_import::ApprovedKind::Vouchers(vouchers),
                                QueuedReads::Vouchers {
                                    catalogue,
                                    groups,
                                    currencies,
                                    invoice_answers,
                                },
                                Some((first, second)),
                            ) => super::approved_import::QueuedAdmission::Vouchers {
                                first,
                                second,
                                catalogue,
                                groups: groups.as_deref(),
                                currencies,
                                company_marks_at_binding: &binding_marks.text,
                                company_marks: &before_marks.text,
                                ledger_binding: vouchers.ledger_binding(),
                                invoice: vouchers.invoice_plan().zip(invoice_answers.as_deref()).map(
                                    |(plan, answers)| super::approved_import::QueuedInvoice {
                                        plan,
                                        answers,
                                    },
                                ),
                            },
                            (
                                super::approved_import::ApprovedKind::Masters(_),
                                QueuedReads::Masters {
                                    admission,
                                    ledgers_first,
                                    ledgers_second,
                                    groups_first,
                                    groups_second,
                                },
                                None,
                            ) => super::approved_import::QueuedAdmission::Masters {
                                batch: admission.batch(),
                                company: admission.company(),
                                ledgers_first,
                                ledgers_second,
                                groups_first,
                                groups_second,
                                company_marks_at_binding: &binding_marks.text,
                                company_marks: &before_marks.text,
                            },
                            (
                                super::approved_import::ApprovedKind::Masters(_),
                                QueuedReads::StockItem {
                                    admission,
                                    reads: stock,
                                },
                                None,
                            ) => super::approved_import::QueuedAdmission::StockItem(
                                super::approved_import::QueuedStockItem::new(
                                    admission,
                                    &stock.0,
                                    &stock.1,
                                    &stock.2,
                                    &binding_marks.text,
                                    &before_marks.text,
                                ),
                            ),
                            _ => {
                                return Err(with_read_evidence(
                                    super::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent
                                        .into(),
                                    admission_evidence.clone(),
                                ))
                            }
                        };
                        let rechecked = recheck_admission(queued)
                            .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                        Ok::<_, anyhow::Error>((admission_evidence, before_marks, rechecked))
                    }
                    .await
                    .map_err(|source| {
                        // The captured reads' evidence stays on top, where the
                        // runtime's callers and tests read it.
                        let evidence = source
                            .downcast_ref::<RuntimeReadFailure>()
                            .map(|failure| failure.evidence.clone());
                        let marked = anyhow::Error::from(
                            super::approved_import::PreIntentQueueRefusal { source },
                        );
                        match evidence {
                            Some(evidence) => with_read_evidence(marked, evidence),
                            None => marked,
                        }
                    })?;
                    // The wire lock for the one import send is taken before its
                    // attempt is recorded (#697), tried once and never waited for:
                    // a wait here would sit between the aim marks read above and
                    // the attempt's record, after which the approval could no
                    // longer be trusted. A taken lock refuses the post here:
                    // nothing recorded, nothing sent. Held, it covers the record
                    // (a local disk write that waits on no other process) and is
                    // spent on the one send.
                    let wire = client.acquire_wire().await.map_err(|refused| {
                        with_read_evidence(
                            anyhow::Error::from(super::approved_import::PreIntentQueueRefusal {
                                source: refused,
                            }),
                            admission_evidence.clone(),
                        )
                    })?;
                    let license = before_dispatch(rechecked).map_err(|error| {
                        let error = match error {
                            super::approved_import::BeforeDispatchError::Refused(refusal) => {
                                anyhow::Error::from(refusal)
                            }
                            super::approved_import::BeforeDispatchError::Other(error) => {
                                anyhow::Error::msg(error)
                            }
                        };
                        with_read_evidence(error, admission_evidence.clone())
                    })?;
                    // The licence the closure returned must cover this request:
                    // a master request is sent only on the intent recorded for
                    // the very bytes it carries, and a voucher request on none
                    // but its own kind's. Anything else is a wiring fault, and
                    // nothing is sent (the intent, if one was recorded, stands).
                    if !super::approved_import::DispatchLicense::licenses(license, &request) {
                        return Err(with_read_evidence(
                            anyhow::Error::from(
                                super::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent,
                            ),
                            admission_evidence.clone(),
                        ));
                    }
                    let mut response_evidence = RuntimeReadEvidence::empty();
                    let body = wire
                        .post_probe_xml(xml, &mut response_evidence)
                        .await
                        .map_err(|error| with_read_evidence(error, admission_evidence.clone()))?;
                    Ok(ApprovedImportDispatch {
                        body,
                        response_evidence,
                        admission_evidence,
                        company_marks_before: before_marks.text,
                    })
                }
            },
        )
        .await
    }

    /// Every loaded company's change marks, one unpaired read through the
    /// endpoint queue (#574). Sent after a native post's response has been
    /// journaled, so a slow or failed read can delay nothing that records the
    /// post. The request is the same admitted marks request the POST was
    /// aimed with.
    pub(crate) async fn read_company_marks_once(
        &self,
        config: TallyConfig,
        request: super::agent_read_request::AgentReadRequest,
    ) -> anyhow::Result<String> {
        let _lease = self.begin_ordinary_read(&config)?;
        let xml = request.into_xml();
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let xml = xml.clone();
            async move { client.post_xml_raw(xml).await.map(|marks| marks.text) }
        })
        .await
    }

    /// LAB-ONLY (audit-sprint 2026-09-14, Phase 3.4/3.5). Posts already-built
    /// import XML directly to the Tally XML gateway through the same
    /// serialized session queue as every other operation, but without the
    /// native-approval / durable-dispatch-ledger machinery
    /// `post_approved_import` layers on top for the production Journal path.
    /// That machinery *is* the production path's safety (one human-approved
    /// Journal at a time); the lab writer's safety is its caller's
    /// `admit_lab_target` re-check before every batch, not this method.
    /// Compiled only behind `lab-writes`; never called from, and never
    /// changes, `agent_import_post.rs` or `approved_import.rs`.
    #[cfg(feature = "lab-writes")]
    pub(crate) async fn post_lab_import(
        &self,
        config: TallyConfig,
        xml: String,
    ) -> anyhow::Result<(String, RuntimeReadEvidence)> {
        let _lease = self.begin_ordinary_read(&config)?;
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let xml = xml.clone();
            async move {
                let mut evidence = RuntimeReadEvidence::empty();
                let body = client.post_probe_xml(xml, &mut evidence).await?;
                Ok((body, evidence))
            }
        })
        .await
    }

    /// The desktop single-company outstandings read (bridge#551). It reads
    /// the Currency masters itself (the classified read), whatever the screen
    /// read before, and admits a book only when Tally names its base INR: the
    /// only master, or among several the one the company names, by its mailing
    /// name. Anything else is refused before any bill. There is no operator
    /// override: bridge#604's "This company uses INR" confirmation is removed.
    /// With several masters, foreign-currency ledgers are left out and the
    /// result is the base-currency-ledgers-only partial.
    ///
    /// A book that changed since that read is the same retryable partial as
    /// one that changed during the outstandings read.
    pub(crate) async fn fetch_operator_outstandings(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        as_of: TallyDate,
        ageing_anchor: OutstandingsAgeingAnchor,
    ) -> anyhow::Result<OutstandingsLoadResult> {
        let witness = match self
            .detect_classified_base_currency_with_extent(config.clone(), identity)
            .await?
            .admit_inr_classified()
        {
            Ok(witness) => witness,
            Err(code) => return Ok(partial_result(code)),
        };
        self.fetch_outstandings_under_witness(
            config,
            identity,
            as_of,
            witness.into(),
            ageing_anchor,
        )
        .await
    }

    /// Outstandings under a witness the caller has already admitted: the
    /// desktop read above, and the all-companies sweep. The witness binds the
    /// currency read's extent, and its base is what each ledger's own currency
    /// is compared with (bridge#551). A book that changed since the currency
    /// read is the same retryable partial as one that changed during the read.
    pub(crate) async fn fetch_outstandings_under_witness(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        as_of: TallyDate,
        witness: OutstandingsCurrencyWitness,
        ageing_anchor: OutstandingsAgeingAnchor,
    ) -> anyhow::Result<OutstandingsLoadResult> {
        match self
            .fetch_outstandings_native_with_currency(
                config,
                identity,
                as_of,
                witness,
                ageing_anchor,
            )
            .await
        {
            Ok((result, _)) => Ok(result),
            Err(error)
                if matches!(
                    error
                        .chain()
                        .find_map(|cause| cause.downcast_ref::<PairedReadValidationError>()),
                    Some(PairedReadValidationError::CurrencyToMasterExtent)
                ) =>
            {
                Ok(partial_result("book_changed_during_read"))
            }
            Err(error) => Err(error),
        }
    }

    /// MCP monetary reads require the observed currency's company extent,
    /// bound into the witness this entry point takes.
    pub(crate) async fn fetch_agent_outstandings_with_evidence(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        as_of: TallyDate,
        currency_witness: impl Into<OutstandingsCurrencyWitness>,
        ageing_anchor: OutstandingsAgeingAnchor,
    ) -> anyhow::Result<(OutstandingsLoadResult, RuntimeReadEvidence)> {
        self.fetch_outstandings_native_with_currency(
            config,
            identity,
            as_of,
            currency_witness.into(),
            ageing_anchor,
        )
        .await
    }

    /// Outstandings via Tally's own `TYPE=Data` bills reports plus one ledger
    /// snapshot.
    ///
    /// Four paired reads, bracketed by a GUID-pinned company extent probe
    /// before and after. The extent probe is what binds identity: the native
    /// report carries **no GUID anywhere**, so it cannot be identity-checked
    /// from its own bytes. It does fail closed on an unloaded company
    /// (`STATUS=0`, `LINEERROR: Could not set 'SVCurrentCompany'`, verified
    /// live 2026-08-07), which the Collection path does not -- that path
    /// silently substitutes whichever company is loaded.
    ///
    /// The bills reports alone are **not** complete: unallocated amounts (on
    /// account, or all of a bill-less ledger's balance) carry no bill reference
    /// and appear in neither report. The ledger snapshot recovers them
    /// exactly, as
    /// `CLOSINGBALANCE - sum(BILLCL)` per party -- measured to 0.00 to the
    /// paisa on every bill-carrying party of both a bill-dominated book (6 of
    /// 10 parties exact, residual Rs 1,05,000) and an on-account-dominated one
    /// (7 of 7 exact, residual Rs 2.79 crore against Rs 10.36 lakh of named
    /// bills). Reporting the bills reports without that residual would show
    /// 3.7% of exposure on the second book, with no error.
    async fn fetch_outstandings_native_with_currency(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
        as_of: TallyDate,
        currency_witness: OutstandingsCurrencyWitness,
        ageing_anchor: OutstandingsAgeingAnchor,
    ) -> anyhow::Result<(OutstandingsLoadResult, RuntimeReadEvidence)> {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        // The calling tool's withdrawal, when it can be withdrawn (#778): a
        // withdrawn call finishes the request in flight and starts no other,
        // so a host that stops waiting does not leave Tally the rest of the
        // read's paired reports (#2119).
        let withdrawal = TOOL_CANCELLATION.try_with(Clone::clone).ok();
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let client = match &withdrawal {
                Some(token) => client.withdrawable(token.clone()),
                None => client,
            };
            let identity = identity.clone();
            let as_of = as_of.clone();
            let currency_witness = currency_witness.clone();
            async move {
                let mut read_evidence = RuntimeReadEvidence::empty();
                let outcome = async {
                    let (boundary_profile, opening_evidence) =
                        observe_read_boundary(&client).await?;
                    read_evidence = opening_evidence;
                    bracket_verified_company_identity(&client, &identity).await?;
                    let company = identity.display_name();
                    let expected_company_guid = identity.company_guid();
                    let extent = client.fetch_company_book_extent(&identity).await?;
                    // The base each ledger's own currency is compared with
                    // (bridge#551).
                    let witness = currency_witness.assertion();
                    let classify_against = witness.base.clone().map_or(
                        LedgerClassification::BaseUnknown,
                        LedgerClassification::Against,
                    );
                    let currency_assertion = witness.require_opening_extent(&extent)?.assertion;
                    if &as_of < extent.books_from() {
                        return Ok((
                            partial_result("as_of_precedes_books_from"),
                            read_evidence.clone(),
                        ));
                    }
                    let books_from = extent.books_from().clone();
                    let snapshot_period = match admit_native_ledger_snapshot_period(
                        boundary_profile,
                        books_from.clone(),
                        as_of.clone(),
                    ) {
                        NativeLedgerSnapshotPeriodAdmission::Period(period) => period,
                        NativeLedgerSnapshotPeriodAdmission::Partial(partial) => {
                            return Ok((partial, read_evidence.clone()));
                        }
                    };
                    let mut total_bytes = 0usize;
                    let read = |kind| {
                        render_native_bills_request(
                            kind,
                            identity.company_name(),
                            &books_from,
                            &as_of,
                        )
                    };
                    let receivable_request = read(NativeBillsReportKind::Receivable);
                    let receivable = client
                        .fetch_native_report_paired(receivable_request.clone())
                        .await
                        .map_err(mark_bills_report_deadline)?;
                    let (receivable_body, encoded_bytes, encoded_sha256) = match receivable {
                        NativePairedRead::Stable {
                            body,
                            encoded_bytes,
                            encoded_sha256,
                        } => (body, encoded_bytes, encoded_sha256),
                        NativePairedRead::Drifted(evidence) => {
                            read_evidence = read_evidence.clone().combine(evidence);
                            return Ok((
                                partial_result("native_bills_report_drifted"),
                                read_evidence.clone(),
                            ));
                        }
                    };
                    total_bytes += encoded_bytes;
                    read_evidence = read_evidence.clone().combine(RuntimeReadEvidence::paired(
                        &receivable_request,
                        encoded_sha256,
                        encoded_bytes,
                    ));

                    // A ledger's immediate parent can be an arbitrary custom
                    // subgroup. The native group snapshot resolves it all the
                    // way to Sundry Debtors/Creditors without importing the
                    // legacy custom-TDL profile.
                    let group_request =
                        render_native_group_snapshot_request(identity.company_name());
                    let groups = client
                        .fetch_native_report_paired(group_request.clone())
                        .await?;
                    let (group_body, encoded_bytes, encoded_sha256) = match groups {
                        NativePairedRead::Stable {
                            body,
                            encoded_bytes,
                            encoded_sha256,
                        } => (body, encoded_bytes, encoded_sha256),
                        NativePairedRead::Drifted(evidence) => {
                            read_evidence = read_evidence.clone().combine(evidence);
                            return Ok((
                                partial_result("native_group_snapshot_drifted"),
                                read_evidence.clone(),
                            ));
                        }
                    };
                    total_bytes += encoded_bytes;
                    read_evidence = read_evidence.clone().combine(RuntimeReadEvidence::paired(
                        &group_request,
                        encoded_sha256,
                        encoded_bytes,
                    ));

                    let payable_request = read(NativeBillsReportKind::Payable);
                    let payable = client
                        .fetch_native_report_paired(payable_request.clone())
                        .await
                        .map_err(mark_bills_report_deadline)?;
                    let (payable_body, encoded_bytes, encoded_sha256) = match payable {
                        NativePairedRead::Stable {
                            body,
                            encoded_bytes,
                            encoded_sha256,
                        } => (body, encoded_bytes, encoded_sha256),
                        NativePairedRead::Drifted(evidence) => {
                            read_evidence = read_evidence.clone().combine(evidence);
                            return Ok((
                                partial_result("native_bills_report_drifted"),
                                read_evidence.clone(),
                            ));
                        }
                    };
                    total_bytes += encoded_bytes;
                    read_evidence = read_evidence.clone().combine(RuntimeReadEvidence::paired(
                        &payable_request,
                        encoded_sha256,
                        encoded_bytes,
                    ));

                    let ledger_request = render_native_ledger_snapshot_request(
                        identity.company_name(),
                        &snapshot_period,
                    );
                    let ledgers = client
                        .fetch_native_report_paired(ledger_request.clone())
                        .await?;
                    let (ledger_body, encoded_bytes, encoded_sha256) = match ledgers {
                        NativePairedRead::Stable {
                            body,
                            encoded_bytes,
                            encoded_sha256,
                        } => (body, encoded_bytes, encoded_sha256),
                        NativePairedRead::Drifted(evidence) => {
                            read_evidence = read_evidence.clone().combine(evidence);
                            return Ok((
                                partial_result("native_ledger_snapshot_drifted"),
                                read_evidence.clone(),
                            ));
                        }
                    };
                    total_bytes += encoded_bytes;
                    read_evidence = read_evidence.clone().combine(RuntimeReadEvidence::paired(
                        &ledger_request,
                        encoded_sha256,
                        encoded_bytes,
                    ));

                    // Re-pin after every read. The native rows cannot be
                    // GUID-checked individually, so an unchanged extent across
                    // the whole sequence is the only identity evidence
                    // available.
                    let closing_extent = client.fetch_company_book_extent(&identity).await?;
                    if closing_extent != extent {
                        return Ok((
                            partial_result("book_changed_during_read"),
                            read_evidence.clone(),
                        ));
                    }
                    bracket_verified_company_identity(&client, &identity).await?;

                    let closing_evidence = confirm_read_boundary(&client, boundary_profile).await?;
                    read_evidence = read_evidence.clone().combine(closing_evidence);
                    // A bill's closing amount is admitted only once its
                    // party is known not to be set aside below (bridge#2071).
                    let receivable_rows =
                        parse_native_bill_rows_unadmitted(&receivable_body, &books_from, &as_of)
                            .map_err(|error| error.in_report("receivable"))?;
                    let payable_rows =
                        parse_native_bill_rows_unadmitted(&payable_body, &books_from, &as_of)
                            .map_err(|error| error.in_report("payable"))?;
                    let snapshot = match classify_against {
                        LedgerClassification::Against(base) => {
                            parse_native_ledger_snapshot_classified(&ledger_body, &base)
                        }
                        LedgerClassification::BaseUnknown => {
                            Err(NativeOutstandingsError::LedgerCurrency(
                                LedgerCurrencyRefusal::BaseUnmatched { ledger: None },
                            ))
                        }
                    };
                    let snapshot = match admit_native_ledger_snapshot(
                        snapshot.map_err(anyhow::Error::from),
                    )? {
                        NativeLedgerSnapshotAdmission::Snapshot(snapshot) => snapshot,
                        NativeLedgerSnapshotAdmission::Partial(partial) => {
                            return Ok((partial, read_evidence.clone()));
                        }
                    };
                    // A book with one Currency master holds no composite
                    // legitimately. Its read keeps the refusal it had
                    // before bridge#642, at the same point and naming the
                    // ledger, rather than setting the ledger aside. This is
                    // decided by the base's master count, not the witness
                    // kind: production reads a one-master book through the
                    // classified witness too. A base that is not known
                    // refuses as one master does.
                    let one_master = currency_witness
                        .assertion()
                        .base
                        .as_ref()
                        .is_none_or(|base| base.is_single_master());
                    if one_master {
                        if let Some(ledger) = snapshot.mixed.first() {
                            return Ok((
                                partial_result(
                                    OutstandingsPartialReason::foreign_currency_ledger_balance(
                                        ledger.clone(),
                                    ),
                                ),
                                read_evidence.clone(),
                            ));
                        }
                    }
                    // A foreign ledger's bills are plain amounts that are
                    // not rupees (TALLY_PROTOCOL_REFERENCE §8.2d), and a
                    // mixed ledger's are rupee amounts behind a balance
                    // that was never read (bridge#642): both leave every
                    // figure, the statement rows included.
                    let foreign = snapshot.foreign;
                    let mixed = snapshot.mixed;
                    let receivable_rows = receivable_rows
                        .admit_except(&foreign, &mixed)
                        .map_err(|error| error.in_report("receivable"))?;
                    let payable_rows = payable_rows
                        .admit_except(&foreign, &mixed)
                        .map_err(|error| error.in_report("payable"))?;
                    let ledger_rows = snapshot.base;
                    let group_rows =
                        parse_native_group_snapshot(&group_body, expected_company_guid)?;

                    // Ageing anchors on the DUE date. Measured 2026-08-07: on a
                    // bill carrying a 30-day credit period Tally's own
                    // BILLOVERDUE counted 61 days, which is the age from
                    // BILLDUE, not the 91 days from BILLDATE. Where no credit
                    // period exists the two dates coincide, so this is correct
                    // on both books.
                    let result = compute_native_outstandings_with_exclusions(
                        company,
                        &receivable_rows,
                        &payable_rows,
                        NativeMasterSnapshot {
                            ledgers: &ledger_rows,
                            groups: NativeGroupSnapshot::Complete(&group_rows),
                        },
                        &foreign,
                        &mixed,
                        ageing_anchor.native_anchor(),
                        &as_of,
                        total_bytes,
                    )?;

                    let crosscheck = native_crosscheck_partial_reason(&result, &as_of);
                    let set_aside = match CurrencyExclusions::new(
                        result.foreign_currency_ledgers_excluded,
                        result.mixed_currency_ledgers_excluded,
                    ) {
                        None => None,
                        // A single-master base refuses a ledger in another
                        // currency before this point (classify_ledger_currencies),
                        // and a composite value above; without a classified
                        // witness no result that sets a ledger aside can be
                        // built, so it refuses here too.
                        Some(exclusions) => match currency_witness.classified_base() {
                            Some(classified) => Some((classified, exclusions)),
                            None => {
                                return Ok((
                                    partial_result("ledger_currency_base_unmatched"),
                                    read_evidence.clone(),
                                ));
                            }
                        },
                    };
                    if let Some(reason) = crosscheck {
                        let withheld = match set_aside {
                            Some((classified, exclusions)) => {
                                OutstandingsLoadResult::WithheldWithLedgersSetAside {
                                    classified,
                                    reason,
                                    exclusions,
                                    synced_at_unix_ms: chrono::Utc::now().timestamp_millis(),
                                }
                            }
                            None => partial_result(reason),
                        };
                        return Ok((withheld, read_evidence.clone()));
                    }

                    let statement_open_bills =
                        all_open_bill_rows(&receivable_rows, &payable_rows, ageing_anchor, &as_of);
                    let statement_unallocated_by_party = all_unallocated_parties(&result.residuals);
                    if let Some((classified, exclusions)) = set_aside {
                        return Ok((
                            OutstandingsLoadResult::BaseCurrencyLedgersOnly {
                                classified,
                                exclusions,
                                synced_at_unix_ms: chrono::Utc::now().timestamp_millis(),
                                base_currency_ledgers: Box::new(BaseCurrencyLedgersOutstandings {
                                    report: result.report,
                                    currency_assertion,
                                    ageing_anchor,
                                    unallocated_total: result.residual_total,
                                    statement_unallocated_by_party,
                                    statement_open_bills,
                                }),
                            },
                            read_evidence.clone(),
                        ));
                    }
                    Ok((
                        OutstandingsLoadResult::Complete {
                            report: Box::new(result.report),
                            read_strategy: OutstandingsReadStrategy::NativeBills,
                            currency_assertion,
                            ageing_anchor,
                            synced_at_unix_ms: chrono::Utc::now().timestamp_millis(),
                            unallocated_total: Some(result.residual_total),
                            statement_unallocated_by_party,
                            statement_open_bills,
                        },
                        read_evidence.clone(),
                    ))
                }
                .await;
                outcome.map_err(|error| with_read_evidence(error, read_evidence))
            }
        })
        .await
    }

    /// Reads the company's currency masters so Bridge can establish the base
    /// currency itself.
    ///
    /// The INR assertion is a real safety property -- formatting a foreign
    /// balance with a rupee symbol misstates money -- but it is a fact Tally
    /// holds, and making the operator click it on every company was a step the
    /// product could answer for itself. This satisfies the assertion rather
    /// than removing it: where the answer is not determinable (several
    /// currencies defined, or a non-Indian one), the caller still has to ask.
    pub async fn detect_base_currency(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
    ) -> anyhow::Result<CompanyCurrency> {
        Ok(self
            .detect_base_currency_with_extent(config, identity)
            .await?
            .currency)
    }

    /// Runs the existing currency probe while retaining its stable company
    /// extent for the party/ledger master document boundary.
    pub(crate) async fn detect_base_currency_with_extent(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
    ) -> anyhow::Result<CompanyCurrencyRead> {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let identity = identity.clone();
            async move {
                let mut evidence = RuntimeReadEvidence::empty();
                let result = async {
                    bracket_verified_company_identity(&client, &identity).await?;
                    // Pin identity first: a currency read against the wrong
                    // company is worse than none.
                    let extent = client.fetch_company_book_extent(&identity).await?;
                    let request = render_company_currency_request(identity.company_name());
                    let body = client.fetch_native_report_paired(request.clone()).await?;
                    let (body, encoded_bytes, encoded_sha256) =
                        body.require_stable(PairedReadValidationError::CurrencyMaster)?;
                    evidence = RuntimeReadEvidence::paired(&request, encoded_sha256, encoded_bytes);
                    let closing_extent = client.fetch_company_book_extent(&identity).await?;
                    if closing_extent != extent {
                        return Err(anyhow::Error::new(
                            PairedReadValidationError::CurrencyExtent,
                        ));
                    }
                    bracket_verified_company_identity(&client, &identity).await?;
                    Ok(CompanyCurrencyRead {
                        currency: parse_company_currency(&body)?,
                        extent,
                    })
                }
                .await;
                result.map_err(|error| with_read_evidence(error, evidence))
            }
        })
        .await
    }

    /// The classified currency read (bridge#551), for the outstandings read
    /// only, inside the same identity and extent bracket as
    /// [`Self::detect_base_currency_with_extent`]. It sends that read's plain
    /// currency request first, so a book with one master sends exactly what
    /// every other monetary read sends. Only with several masters does it
    /// re-read them with `ORIGINALNAME` and read the company's own
    /// `CURRENCYNAME` from the `Company` collection, which identify the base
    /// (TALLY_PROTOCOL_REFERENCE §9.10a.2).
    pub(crate) async fn detect_classified_base_currency_with_extent(
        &self,
        config: TallyConfig,
        identity: &VerifiedCompanyIdentity,
    ) -> anyhow::Result<ClassifiedCompanyCurrencyRead> {
        let _lease = self.begin_ordinary_read(&config)?;
        let identity = identity.clone();
        self.execute(config, ReadRetryPolicy::SINGLE_ATTEMPT, move |client| {
            let identity = identity.clone();
            async move { read_classified_currency_with_extent(&client, &identity).await }
        })
        .await
    }

    pub(super) async fn post_xml_cancellable_validated<P>(
        &self,
        config: TallyConfig,
        request: SealedReadRequest,
        cancellation: CancellationToken,
        validate_application_response: P,
    ) -> anyhow::Result<String>
    where
        P: Fn(&str) -> bool + Send + Sync,
    {
        let _lease = self.begin_ordinary_read(&config)?;
        let (request_xml, retry) = request.into_parts();
        let validate_application_response = Arc::new(validate_application_response);
        self.execute_cancellable(config, Some(cancellation), retry, move |client| {
            let request_xml = request_xml.clone();
            let validate_application_response = Arc::clone(&validate_application_response);
            async move {
                let xml = client.post_xml(request_xml).await?;
                if validate_application_response(&xml) {
                    Ok(xml)
                } else {
                    Err(anyhow::Error::new(
                        TallyRuntimeReadError::ApplicationResponseRejected,
                    ))
                }
            }
        })
        .await
    }

    pub fn cancel_request(&self, request_id: &str) -> anyhow::Result<bool> {
        if request_id.is_empty()
            || request_id.len() > 256
            || request_id.chars().any(char::is_control)
        {
            anyhow::bail!("Tally request ID is invalid");
        }
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally runtime session registry is unavailable"))?;
        for slot in sessions.values() {
            if slot.session.cancel(request_id)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn snapshots(&self) -> anyhow::Result<Vec<TallySessionSnapshot>> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally runtime session registry is unavailable"))?;
        let mut snapshots = sessions
            .values()
            .map(|slot| {
                let endpoint = EndpointIdentity::new(slot.session.endpoint.as_str().to_string())
                    .map_err(anyhow::Error::new)?;
                slot.session
                    .snapshot(self.control.endpoint_snapshot(&endpoint))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        snapshots.sort_by(|left, right| left.canonical_endpoint.cmp(&right.canonical_endpoint));
        Ok(snapshots)
    }

    /// The review cache's current probe for `config`'s endpoint, if any. Only tests look
    /// at it: a production caller reserves it by review id instead.
    #[cfg(test)]
    pub fn cached_probe(&self, config: &TallyConfig) -> anyhow::Result<Option<TallyProbeResult>> {
        let endpoint = EndpointKey::from_config(config)?;
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally runtime session registry is unavailable"))?;
        let Some(session) = sessions
            .get(&endpoint)
            .map(|slot| Arc::clone(&slot.session))
        else {
            return Ok(None);
        };
        let cached = session
            .cached_probe
            .read()
            .map_err(|_| anyhow::anyhow!("Tally capability cache is unavailable"))?
            .as_ref()
            .map(|probe| probe.result.clone());
        Ok(cached)
    }

    pub(crate) fn master_ledger_export_boundary_profile_from_profile(
        &self,
        profile: Option<&bridge_tally_core::CapabilityProfile>,
    ) -> DateBoundaryProfile {
        select_date_boundary_profile(profile)
    }

    pub fn reserve_cached_probe_fresh(
        &self,
        config: &TallyConfig,
        expected_review_id: &str,
        max_age_ms: i64,
    ) -> anyhow::Result<Option<CachedProbeReservation>> {
        if !(1..=600_000).contains(&max_age_ms) {
            anyhow::bail!("Tally capability cache freshness bound is invalid");
        }
        let endpoint = EndpointKey::from_config(config)?;
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally runtime session registry is unavailable"))?;
        let Some(session) = sessions
            .get(&endpoint)
            .map(|slot| Arc::clone(&slot.session))
        else {
            return Ok(None);
        };
        let now = chrono::Utc::now().timestamp_millis();
        let mut cache = session
            .cached_probe
            .write()
            .map_err(|_| anyhow::anyhow!("Tally capability cache is unavailable"))?;
        if session.active_ordinary_reads.load(Ordering::Acquire) != 0 {
            anyhow::bail!("Tally read operation is already in progress");
        }
        let Some(probe) = cache.as_mut() else {
            return Ok(None);
        };
        if probe.review_id != expected_review_id
            || probe.reserved
            || probe.freshness_origin_unix_ms > now
            || now.saturating_sub(probe.freshness_origin_unix_ms) > max_age_ms
        {
            return Ok(None);
        }
        probe.reserved = true;
        let reservation = CachedProbeReservation {
            session: Arc::clone(&session),
            review_id: probe.review_id.clone(),
            observed_at_unix_ms: probe.observed_at_unix_ms,
            result: probe.result.clone(),
            armed: true,
        };
        drop(cache);
        Ok(Some(reservation))
    }

    fn begin_ordinary_read(&self, config: &TallyConfig) -> anyhow::Result<OrdinaryReadLease> {
        let endpoint = EndpointKey::from_config(config)?;
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Tally runtime session registry is unavailable"))?;
        let Some(session) = sessions
            .get(&endpoint)
            .map(|slot| Arc::clone(&slot.session))
        else {
            drop(sessions);
            let session = self.session(config.clone())?;
            return self.begin_ordinary_read_for_session(session);
        };
        drop(sessions);
        self.begin_ordinary_read_for_session(session)
    }

    fn begin_ordinary_read_for_session(
        &self,
        session: Arc<TallySession>,
    ) -> anyhow::Result<OrdinaryReadLease> {
        let cache = session
            .cached_probe
            .write()
            .map_err(|_| anyhow::anyhow!("Tally capability cache is unavailable"))?;
        if cache.as_ref().is_some_and(|probe| probe.reserved) {
            anyhow::bail!("Tally reviewed setup operation is in progress");
        }
        session
            .active_ordinary_reads
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                count.checked_add(1)
            })
            .map_err(|_| anyhow::anyhow!("Tally read admission capacity is unavailable"))?;
        drop(cache);
        Ok(OrdinaryReadLease { session })
    }
}

fn classify_error(error: &anyhow::Error) -> HealthOutcome {
    match classify_failure(error) {
        ReadFailureClass::Connection
        | ReadFailureClass::RequestTimeout
        | ReadFailureClass::RequestFailed
        | ReadFailureClass::ResponseBodyFailed
        | ReadFailureClass::HttpServer
        | ReadFailureClass::RateLimited => HealthOutcome::TransportFailure,
        ReadFailureClass::HttpClient
        | ReadFailureClass::SizeLimit
        | ReadFailureClass::Decode
        | ReadFailureClass::Application
        | ReadFailureClass::Validation => HealthOutcome::ApplicationRejected,
    }
}

fn classify_failure(error: &anyhow::Error) -> ReadFailureClass {
    if matches!(
        error
            .chain()
            .find_map(|cause| cause.downcast_ref::<TallyRuntimeReadError>()),
        Some(TallyRuntimeReadError::ApplicationResponseRejected)
    ) {
        return ReadFailureClass::Application;
    }
    let transport_error = error.downcast_ref::<TallyTransportError>().or_else(|| {
        error
            .chain()
            .find_map(|cause| cause.downcast_ref::<TallyTransportError>())
    });
    match transport_error {
        Some(TallyTransportError::ConnectionFailed) => ReadFailureClass::Connection,
        Some(TallyTransportError::RequestTimedOut) => ReadFailureClass::RequestTimeout,
        Some(TallyTransportError::RequestFailed) => ReadFailureClass::RequestFailed,
        // The response head had arrived, so Tally had begun answering (I7, section 5.2).
        Some(
            TallyTransportError::ResponseTruncated | TallyTransportError::ResponseReadFailed,
        ) => ReadFailureClass::ResponseBodyFailed,
        Some(TallyTransportError::HttpStatus { status: 429 }) => ReadFailureClass::RateLimited,
        Some(TallyTransportError::HttpStatus { status }) if *status >= 500 => {
            ReadFailureClass::HttpServer
        }
        Some(TallyTransportError::HttpStatus { .. }) => ReadFailureClass::HttpClient,
        Some(
            TallyTransportError::RequestTooLarge { .. }
            | TallyTransportError::ResponseTooLarge { .. },
        ) => ReadFailureClass::SizeLimit,
        Some(
            TallyTransportError::UnsupportedContentEncoding
            | TallyTransportError::InvalidEncoding { .. }
            | TallyTransportError::EmptyAnswer,
        ) => ReadFailureClass::Decode,
        Some(
            TallyTransportError::EndpointInvalid { .. }
            | TallyTransportError::PolicyInvalid { .. }
            | TallyTransportError::ClientInitializationFailed
            // A wire-gate refusal sent nothing: it is neither retried by the
            // read policy (the gate already waited its bound) nor a transport
            // failure for the circuit breaker. Nor is a send its caller
            // withdrew before it started (#778).
            | TallyTransportError::WireRefused { .. }
            | TallyTransportError::SendWithdrawn,
        ) => ReadFailureClass::Validation,
        None => ReadFailureClass::Validation,
    }
}

fn map_execution_error(error: ReadExecutionError<anyhow::Error>) -> anyhow::Error {
    match error {
        ReadExecutionError::Attempt(error) => error,
        ReadExecutionError::Cancelled => anyhow::Error::new(TallyRuntimeControlError::Cancelled),
        ReadExecutionError::QueueDeadline => {
            anyhow::Error::new(TallyRuntimeControlError::QueueDeadline)
        }
        ReadExecutionError::CircuitRejected {
            reason: CircuitRejectReason::Cooldown,
            ..
        } => anyhow::Error::new(TallyRuntimeControlError::CircuitCooldown),
        ReadExecutionError::CircuitRejected {
            reason: CircuitRejectReason::HalfOpenProbeInFlight,
            ..
        } => anyhow::Error::new(TallyRuntimeControlError::HalfOpenProbeInFlight),
        ReadExecutionError::EndpointSessionLimit => {
            anyhow::Error::new(TallyRuntimeControlError::EndpointSessionCapacity)
        }
    }
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
