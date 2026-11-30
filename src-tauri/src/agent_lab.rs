//! LAB-ONLY additive surface (audit-sprint 2026-09-14, Phase 3.1/3.2).
//!
//! This entire file is compiled only behind the `lab-writes` Cargo feature
//! (not default; never enabled in a release/CI workflow -- see
//! `tests/lab_writes_ci_gate.rs`), and every tool it registers additionally
//! refuses at runtime unless `BRIDGE_LAB_WRITES=1` is set. It never modifies
//! the production write guards (`agent_import.rs`, `agent_import_post.rs`,
//! `approved_import.rs`); this module adds a parallel, narrowly-scoped
//! surface rather than changing those. Scope for this pass (3.1/3.2): the
//! shared lab guard machinery (a later lab writer will reuse
//! `admit_lab_target`) and one read-only tool, `lab_read_inventory`. No Tally
//! write path exists anywhere in this file; it writes only lab evidence under
//! the data folder (each exchange, and a kept audit read).
//!
//! No signed compatibility evidence exists for any inventory field read here
//! on any Tally release/mode:
//! every value this tool returns is exploratory, not a qualified claim.

use super::failure_code::{CompanyReadCode, LabToolCode, ReadCode};
use super::*;
use bridge_tally_protocol::native_outstandings::NativeLedgerExportPeriod;
use bridge_tally_protocol::outstandings_shared::DateBoundaryProfile;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

// Phase 3.4/3.5: the lab writer tools (`lab_import_masters`,
// `lab_import_vouchers`). Kept in its own file for size; reuses this
// module's guard/evidence machinery (`admit_lab_target`, `lab_post_read`,
// `persist_lab_exchange`, `lab_evidence_dir`, `parse_lab_master_rows`) via
// the same private-item-visible-to-descendant-module path this file itself
// uses for `agent.rs`'s items.
#[path = "agent_lab_import.rs"]
pub(super) mod import;
pub(super) use import::{lab_import_masters, lab_import_vouchers};

// ---------------------------------------------------------------------------
// Env gates
// ---------------------------------------------------------------------------

/// `BRIDGE_LAB_WRITES=1` gate. Read fresh on every call -- this is a lab
/// safety gate, not a cached setting, so flipping the env var takes effect on
/// the very next call rather than only after a restart.
pub(super) fn env_lab_writes_enabled() -> bool {
    matches!(
        env::var("BRIDGE_LAB_WRITES").as_deref(),
        Ok("1") | Ok("true")
    )
}

pub(super) fn require_lab_writes_env() -> Result<(), String> {
    env_lab_writes_enabled()
        .then_some(())
        .ok_or_else(|| LabToolCode::WritesDisabled.as_str().to_string())
}

/// The lab guard configuration: the one company lab tools may touch, and the
/// companies they must never see loaded. Every field is required; any
/// absence or malformed value fails closed before any Tally request is made.
#[cfg_attr(test, derive(Debug, PartialEq))]
struct LabGuardConfig {
    target_guid: String,
    deny_guids: Vec<String>,
}

impl LabGuardConfig {
    fn from_env() -> Result<Self, String> {
        let target = env::var("BRIDGE_LAB_TARGET_GUID")
            .map_err(|_| LabToolCode::TargetGuidRequired.as_str().to_string())?;
        // The deny list may be absent: a write is then admitted only while the target is the
        // only company loaded (#972, see `admit_lab_target`).
        let deny_raw = env::var("BRIDGE_LAB_DENY_GUIDS").unwrap_or_default();
        Self::from_values(&target, &deny_raw)
    }

    /// Pure parser over already-read env values -- kept separate from
    /// [`Self::from_env`] so tests exercise parsing without mutating the
    /// process-wide `std::env`, which is unsound to do from parallel test
    /// threads.
    fn from_values(target: &str, deny_raw: &str) -> Result<Self, String> {
        let target_guid = parse_native_company_guid(target.trim())
            .map_err(|_| LabToolCode::TargetGuidInvalid.as_str().to_string())?
            .as_str()
            .to_owned();
        let mut deny_guids = Vec::new();
        for candidate in deny_raw.split(',') {
            let candidate = candidate.trim();
            if candidate.is_empty() {
                continue;
            }
            let guid = parse_native_company_guid(candidate)
                .map_err(|_| LabToolCode::DenyGuidsInvalid.as_str().to_string())?
                .as_str()
                .to_owned();
            deny_guids.push(guid);
        }
        if deny_guids
            .iter()
            .any(|guid| guid.eq_ignore_ascii_case(&target_guid))
        {
            return Err(LabToolCode::DenyGuidsInvalid.as_str().to_string());
        }
        Ok(Self {
            target_guid,
            deny_guids,
        })
    }
}

// ---------------------------------------------------------------------------
// Guard admission
// ---------------------------------------------------------------------------

/// The always-on lab preconditions: `BRIDGE_LAB_WRITES=1`, the Tally endpoint
/// pinned to port 9001, `BRIDGE_LAB_TARGET_GUID` present and well-formed, and
/// `BRIDGE_LAB_DENY_GUIDS` well-formed when present. Every lab tool call requires these,
/// `lab_read_inventory` included -- but a *read* does not require the target
/// to be the company being read, or to be the company currently loaded (that
/// stronger requirement, [`admit_lab_target`], is scoped to a write batch:
/// "before every write batch, observed loaded companies must include target
/// and exclude every deny GUID").
fn require_lab_read_guards(server: &Server) -> Result<LabGuardConfig, ToolFailure> {
    require_lab_writes_env().map_err(ToolFailure::from)?;
    if server.settings.endpoint.port != 9001 {
        return Err(LabToolCode::PortNot9001.as_str().to_string().into());
    }
    LabGuardConfig::from_env().map_err(ToolFailure::from)
}

/// Re-verifies every lab guard immediately before a lab **write batch**: the
/// port, the deny/target loaded-company set, and the target's 4-field
/// identity. Two independent company-list reads are deliberate -- one for
/// the loaded-set check below, one inside `verified_company` for identity --
/// matching the paranoia the production write path already applies
/// immediately before dispatch (`require_unique_company_scope`).
///
/// The returned `VerifiedCompanyIdentity`'s exact `display_name()` is the
/// only company name a lab writer may render into `SVCURRENTCOMPANY` --
/// that makes "SVCURRENTCOMPANY = target's exact name" a structural property
/// of any request built from this identity, not a separate check that could
/// drift out of sync with it.
///
/// With no deny list, the batch is admitted only while the target is the only
/// company Tally has loaded: a write that lands in the wrong company then lands
/// in the target (#972). With a deny list, the existing rule stands: no denied
/// company loaded, and the target loaded. The lab write tools call this;
/// `lab_read_inventory` (read-only) intentionally does not -- see
/// [`require_lab_read_guards`].
pub(super) async fn admit_lab_target(
    server: &Server,
) -> Result<(TallyCompany, VerifiedCompanyIdentity, Evidence), ToolFailure> {
    let config = require_lab_read_guards(server)?;
    let (companies, evidence) = server.companies().await?;
    let loaded = companies
        .iter()
        .map(|company| company.guid.as_deref())
        .collect::<Vec<_>>();
    if let Some(code) = loaded_set_refusal(&config, &loaded) {
        return Err(ToolFailure::from(code.to_string()).with_prior_evidence(evidence));
    }
    let (company, identity, verify_evidence) =
        server
            .verified_company(&config.target_guid)
            .await
            .map_err(|failure| failure.with_prior_evidence(evidence.clone()))?;
    Ok((
        company,
        identity,
        combine_evidence(evidence, verify_evidence),
    ))
}

/// Why a write batch is refused for the set of companies Tally has loaded, if it is (#972), in
/// the order the checks run. With no deny list, the target must be the only company loaded.
/// With one, no denied company may be loaded; either way the target must be.
fn loaded_set_refusal(config: &LabGuardConfig, loaded: &[Option<&str>]) -> Option<&'static str> {
    if config.deny_guids.is_empty()
        && !loaded_set_is_exactly_target(loaded.iter().copied(), &config.target_guid)
    {
        return Some(LabToolCode::DenyGuidsRequired.as_str());
    }
    let denied = loaded.iter().flatten().any(|guid| {
        config
            .deny_guids
            .iter()
            .any(|deny| deny.eq_ignore_ascii_case(guid))
    });
    if denied {
        return Some(LabToolCode::SourceCompanyLoaded.as_str());
    }
    let target_loaded = loaded
        .iter()
        .flatten()
        .any(|guid| guid.eq_ignore_ascii_case(&config.target_guid));
    (!target_loaded).then_some(LabToolCode::TargetNotLoaded.as_str())
}

/// Whether the loaded companies are one company, the target: at least one is loaded, and every
/// one has a GUID equal to the target's. A company without a GUID is another company.
fn loaded_set_is_exactly_target<'a>(
    loaded: impl IntoIterator<Item = Option<&'a str>>,
    target_guid: &str,
) -> bool {
    let mut any = false;
    for guid in loaded {
        any = true;
        if !guid.is_some_and(|guid| guid.eq_ignore_ascii_case(target_guid)) {
            return false;
        }
    }
    any
}

// ---------------------------------------------------------------------------
// Local evidence persistence -- every lab request/response, with sha256
// ---------------------------------------------------------------------------

fn lab_evidence_dir(server: &Server) -> Result<PathBuf, String> {
    let dir = server.settings.data_dir.join("lab");
    ensure_private_directory(&dir).map_err(|error| match error {
        DirectoryAdmissionError::Unavailable => LabToolCode::DirUnavailable.as_str().to_string(),
        #[cfg(unix)]
        DirectoryAdmissionError::Permissions => {
            LabToolCode::DirPermissionsFailed.as_str().to_string()
        }
    })?;
    Ok(dir)
}

/// Persists the raw request and response bytes for one lab Tally exchange
/// under `data_dir/lab/`, named and manifested by their own sha256 -- every
/// lab request/response is retained, not just its receipt (contrast
/// `egress_log`, which deliberately never persists raw bodies).
fn persist_lab_exchange(
    server: &Server,
    tool: &str,
    request_xml: &str,
    response_xml: &str,
) -> Result<(), String> {
    let dir = lab_evidence_dir(server)?;
    let request_sha256 = sha256_hex(request_xml.as_bytes());
    let response_sha256 = sha256_hex(response_xml.as_bytes());
    write_private_file(
        &dir.join(format!("{request_sha256}.request.xml")),
        request_xml.as_bytes(),
    )?;
    write_private_file(
        &dir.join(format!("{response_sha256}.response.xml")),
        response_xml.as_bytes(),
    )?;
    let record = json!({
        "tool": tool,
        "at": Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        "request_sha256": request_sha256,
        "response_sha256": response_sha256,
    });
    append_egress_line(&dir.join("lab-manifest.jsonl"), &record.to_string())
        .map_err(|code| code.as_str().to_string())
}

/// The guards a kept audit read must pass, before the read is made: the
/// always-on lab preconditions (lab writes on, port 9001, a well-formed target
/// and deny list), and the company being read being the lab's target. A run
/// keeps a book only when `BRIDGE_LAB_TARGET_GUID` names it on purpose; the
/// deny list never holds the target (`LabGuardConfig::from_values`), so the
/// target check also keeps out every denied company.
pub(super) fn admit_audit_read_capture(
    server: &Server,
    company_guid: &str,
) -> Result<CaptureGrant, ToolFailure> {
    let config = require_lab_read_guards(server)?;
    capture_target_admitted(&config, company_guid).map_err(ToolFailure::from)?;
    Ok(CaptureGrant(()))
}

/// Proof that `admit_audit_read_capture` passed for this call:
/// `persist_audit_read` takes one, so a read cannot be kept without the guards.
pub(super) struct CaptureGrant(());

fn capture_target_admitted(config: &LabGuardConfig, company_guid: &str) -> Result<(), String> {
    if company_guid.eq_ignore_ascii_case(&config.target_guid) {
        Ok(())
    } else {
        Err(LabToolCode::AuditReadNotTarget.as_str().to_string())
    }
}

/// Writes an admitted audit read to `data_dir/lab/audit-reads/<manifest
/// sha256>/` as the directory `Read::open` and the crate's `local_parity`
/// read, so a real-book parity record can be made from exactly what the audit
/// read sent and admitted. The tool's answer does not change. The folder is
/// new for each read: one that already exists is refused, never written into.
/// It holds a book's raw answers and stays on this computer; it is written
/// only for the lab's target company (`admit_audit_read_capture`). Nothing
/// deletes it: committing none of it, and deleting a client book's copy at the
/// end of its review cycle (the manifest line names the company), are the
/// lab's own duties, not this code's.
pub(super) fn persist_audit_read(
    server: &Server,
    _grant: CaptureGrant,
    stored: &super::audit_read::StoredRead,
) -> Result<(), String> {
    let reads = lab_evidence_dir(server)?.join("audit-reads");
    private_dir(&reads)?;
    write_audit_read(&reads, stored)?;
    let record = json!({
        "tool": "audit_test_run",
        "at": Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        "read_id": stored.read_id,
        // The company, so a client book's copy can be found and deleted at
        // the end of its review cycle.
        "company_guid": stored.company_guid,
        "manifest_sha256": stored.manifest_sha256,
        "parts": stored.blobs.len(),
    });
    append_egress_line(
        &lab_evidence_dir(server)?.join("lab-manifest.jsonl"),
        &record.to_string(),
    )
    .map_err(|code| code.as_str().to_string())
}

/// The read's own folder under `reads`, made new, then its manifest and parts.
pub(super) fn write_audit_read(
    reads: &std::path::Path,
    stored: &super::audit_read::StoredRead,
) -> Result<(), String> {
    // A manifest path is `parts/` and one plain file name: anything else
    // could leave the read's folder. Every name is checked before anything is
    // written.
    let parts = stored
        .blobs
        .iter()
        .map(|(path, bytes)| {
            path.strip_prefix("parts/")
                .filter(|name| {
                    !name.is_empty() && *name != ".." && *name != "." && !name.contains(['/', '\\'])
                })
                .map(|name| (name, bytes))
                .ok_or_else(|| LabToolCode::EvidenceWriteFailed.as_str().to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let dir = reads.join(&stored.manifest_sha256);
    // Not recursive, so a folder that already exists is refused; owner-only
    // from creation, as `ensure_private_directory` then checks.
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir).map_err(|error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => LabToolCode::AuditReadExists.as_str().to_string(),
        _ => LabToolCode::EvidenceWriteFailed.as_str().to_string(),
    })?;
    private_dir(&dir)?;
    private_dir(&dir.join("parts"))?;
    write_private_file(&dir.join("manifest.json"), &stored.manifest)?;
    for (name, bytes) in parts {
        write_private_file(&dir.join("parts").join(name), bytes)?;
    }
    Ok(())
}

fn private_dir(dir: &std::path::Path) -> Result<(), String> {
    ensure_private_directory(dir).map_err(|error| match error {
        DirectoryAdmissionError::Unavailable => LabToolCode::DirUnavailable.as_str().to_string(),
        #[cfg(unix)]
        DirectoryAdmissionError::Permissions => {
            LabToolCode::DirPermissionsFailed.as_str().to_string()
        }
    })
}

fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    super::local_file::write_private_file(path, bytes)
        .map_err(|_| LabToolCode::EvidenceWriteFailed.as_str().to_string())
}

/// A `post_read` that additionally persists the exchange (§ above) before
/// returning. All lab reads go through this, never the bare `post_read`.
async fn lab_post_read(
    server: &Server,
    identity: &VerifiedCompanyIdentity,
    tool: &str,
    request: ReadRequest,
) -> Result<(String, Evidence), ToolFailure> {
    let request_xml = request.as_str().to_string();
    let (response, evidence) = server.post_read(identity, request).await?;
    persist_lab_exchange(server, tool, &request_xml, &response)
        .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
    Ok((response, evidence))
}

// ---------------------------------------------------------------------------
// Master reads: units, godowns, stock groups, stock items
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub(super) enum LabMasterKind {
    Unit,
    Godown,
    StockGroup,
    StockItem,
}

impl LabMasterKind {
    const ALL: [Self; 4] = [Self::Unit, Self::Godown, Self::StockGroup, Self::StockItem];

    fn tally_type(self) -> &'static str {
        match self {
            Self::Unit => "Unit",
            Self::Godown => "Godown",
            Self::StockGroup => "StockGroup",
            Self::StockItem => "StockItem",
        }
    }

    fn fetch_fields(self) -> &'static str {
        match self {
            Self::Unit => "NAME,ORIGINALNAME,ISSIMPLEUNIT,DECIMALPLACES,GUID,MASTERID,ALTERID",
            Self::Godown => "NAME,PARENT,GUID,MASTERID,ALTERID",
            Self::StockGroup => "NAME,PARENT,GUID,MASTERID,ALTERID",
            Self::StockItem => {
                "NAME,PARENT,BASEUNITS,OPENINGBALANCE,OPENINGRATE,OPENINGVALUE,\
                GSTAPPLICABLE,GSTTYPEOFSUPPLY,HSNCODE,GSTHSNNAME,GUID,MASTERID,ALTERID"
            }
        }
    }

    fn result_key(self) -> &'static str {
        match self {
            Self::Unit => "units",
            Self::Godown => "godowns",
            Self::StockGroup => "stock_groups",
            Self::StockItem => "stock_items",
        }
    }
}

/// Reads masters in the company's own book-start period, with the endpoint's
/// date-boundary profile observed live on both sides of the read.
///
/// A master's `OPENINGBALANCE` (a ledger's opening amount, a stock item's
/// opening quantity) is the opening of the period the request loads. With no
/// `SVFROMDATE` Tally uses its loaded display period, so on a company whose
/// display period is not its first, an undated read reports a later
/// period's opening: a correct write reads back as a mismatch and a wrong one
/// can match (protocol reference §5.5; bridge#568).
///
/// The period is `SVFROMDATE = SVTODATE = BOOKSFROM` of the verified
/// identity, and callers supply only the renderer, so no call site can send
/// another period. As in the production ledger export, a cached status call
/// is not admission: the licence mode is observed immediately before the
/// read (an unobserved mode refuses), Education refuses a book start it would
/// not honour instead of widening it, and a mode that changed by the end of
/// the read refuses the read.
pub(super) async fn lab_dated_master_read(
    server: &Server,
    identity: &VerifiedCompanyIdentity,
    tool: &str,
    render: impl FnOnce(&NativeLedgerExportPeriod) -> Result<ReadRequest, String>,
) -> Result<(String, Evidence), ToolFailure> {
    let (opening_boundary, mut evidence) = observe_lab_boundary(server).await?;
    let request = book_start_period(opening_boundary, identity.books_from_yyyymmdd())
        .and_then(|period| render(&period))
        .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
    let (xml, read_evidence) = lab_post_read(server, identity, tool, request)
        .await
        .map_err(|failure| failure.with_prior_evidence(evidence.clone()))?;
    evidence = combine_evidence(evidence, read_evidence);
    let (closing_boundary, closing_evidence) = observe_lab_boundary(server)
        .await
        .map_err(|failure| failure.with_prior_evidence(evidence.clone()))?;
    evidence = combine_evidence(evidence, closing_evidence);
    if closing_boundary != opening_boundary {
        return Err(ToolFailure::from(
            LabToolCode::MasterPeriodBoundaryChanged
                .as_str()
                .to_string(),
        )
        .with_prior_evidence(evidence));
    }
    Ok((xml, evidence))
}

/// The endpoint's date-boundary profile, observed now, by the runtime's own
/// admission rule for opening balances.
async fn observe_lab_boundary(
    server: &Server,
) -> Result<(DateBoundaryProfile, Evidence), ToolFailure> {
    let (probe, wire) = server
        .runtime
        .probe_with_wire_evidence(server.tally_config())
        .await
        .map_err(|error| {
            ToolFailure::from_runtime(LabToolCode::MasterPeriodUnobserved.as_str(), error)
        })?;
    let evidence = evidence_from_runtime_read(wire);
    let boundary =
        crate::tally::runtime::observed_opening_boundary(&probe.profile).map_err(|_| {
            ToolFailure::from(LabToolCode::MasterPeriodUnobserved.as_str().to_string())
                .with_prior_evidence(evidence.clone())
        })?;
    Ok((boundary, evidence))
}

/// The book start as both bounds of a master read, admitted by `boundary`.
fn book_start_period(
    boundary: DateBoundaryProfile,
    books_from_yyyymmdd: &str,
) -> Result<NativeLedgerExportPeriod, String> {
    let books_from = bridge_tally_core::TallyDate::parse(books_from_yyyymmdd.to_string())
        .map_err(|_| LabToolCode::MasterPeriodInvalid.as_str().to_string())?;
    NativeLedgerExportPeriod::new(boundary, books_from.clone(), books_from)
        .map_err(|_| LabToolCode::MasterPeriodUnsupported.as_str().to_string())
}

pub(super) fn render_lab_master_collection(
    company: &str,
    kind: LabMasterKind,
    period: &NativeLedgerExportPeriod,
) -> Result<String, String> {
    let company = ValidatedCompanyName::new(company.to_string())
        .map_err(|_| CompanyReadCode::NameInvalid.as_str().to_string())?;
    let object_type = kind.tally_type();
    let name = format!("Bridge Lab {object_type}s");
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            r#"<SVFROMDATE TYPE="Date">{}</SVFROMDATE><SVTODATE TYPE="Date">{}</SVTODATE>"#,
            period.from().as_str(),
            period.to().as_str(),
        ),
    );
    Ok(format!(
        r#"<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>{name}</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><COLLECTION NAME="{name}" ISMODIFY="No"><TYPE>{object_type}</TYPE><FETCH>{}</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"#,
        kind.fetch_fields()
    ))
}

/// Accumulates the text of the element currently open so that a value is
/// written only when that element closes with no child having intervened.
///
/// Both lab parsers previously kept a bare `current_tag` and appended every
/// text event to it at a depth derived from `path`. Tally's real responses
/// break that: they are CRLF-indented and carry hundreds of self-closing
/// elements inside a single container -- 274 in one captured inventory entry --
/// and `trim_text(false)` delivers the whitespace between every pair of
/// children as its own `Text` event. A self-closing element arrives as
/// `Event::Empty`, which never updated `current_tag`, so one stale tag absorbed
/// a whole indentation run. That is bridge#379: an entry's `AMOUNT` read back
/// as `"-8000.00\r\n      \r\n      ..."` with forty-odd fragments appended.
///
/// Buffering removes the ambiguity: text belongs to a field only if that field
/// is still the innermost open element when it closes.
#[derive(Default)]
struct LabTextBuffer {
    tag: String,
    text: String,
    live: bool,
}

impl LabTextBuffer {
    /// An element opened. Whatever the enclosing element had accumulated was
    /// the whitespace between its children, so it is dropped.
    fn open(&mut self, tag: &str) {
        self.tag.clear();
        self.tag.push_str(tag);
        self.text.clear();
        self.live = true;
    }

    /// A self-closing element appeared. Like `open`, it proves the enclosing
    /// element is a container, but it carries no text of its own.
    fn abandon(&mut self) {
        self.text.clear();
        self.live = false;
    }

    fn push(&mut self, value: &str) {
        if self.live {
            self.text.push_str(value);
        }
    }

    /// Yields the field name and value when `end` closes a leaf that actually
    /// held text. An element with no text yields nothing rather than an empty
    /// key, so an attribute-supplied value is not overwritten by its own empty
    /// element.
    fn close(&mut self, end: &str) -> Option<(String, String)> {
        let field = if self.live && self.tag == end && !self.text.is_empty() {
            Some((self.tag.clone(), std::mem::take(&mut self.text)))
        } else {
            None
        };
        self.text.clear();
        self.live = false;
        field
    }
}

/// Parses a flat master collection (`<UNIT NAME="...">...</UNIT>` etc, one
/// level under `COLLECTION`) into raw field maps. Deliberately conservative
/// like the production parsers: an unexpected non-row child of `COLLECTION`
/// fails closed rather than being silently skipped.
fn parse_lab_master_rows(
    xml: &str,
    row_tag: &str,
) -> Result<Vec<BTreeMap<String, String>>, String> {
    let marked = mark_agent_xml(xml);
    let xml = marked.as_ref();
    validate_agent_envelope(xml).map_err(|code| code.as_str().to_string())?;
    let row_tag = row_tag.to_ascii_uppercase();
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut path: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    let mut current: Option<BTreeMap<String, String>> = None;
    // The row's `NAME=` attribute, held aside rather than written straight into
    // the row. Tally emits both the attribute and a `<NAME>` child element
    // (`<UNIT NAME="KGS" ...><NAME>KGS</NAME>`), and appending the second onto
    // the first is what read a unit back as `KGSKGS` -- the other half of
    // bridge#379. The element is authoritative; the attribute is the fallback.
    let mut attribute_name: Option<String> = None;
    let mut buffer = LabTextBuffer::default();
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(event)) => {
                let tag = event.name().as_ref().to_ascii_uppercase();
                let at_collection = path == ["ENVELOPE", "BODY", "DATA", "COLLECTION"];
                if at_collection {
                    if tag != row_tag {
                        return Err(ReadCode::ReadProtocolInvalid.as_str().to_string());
                    }
                    attribute_name = None;
                    for attribute in event.attributes() {
                        let attribute = attribute
                            .map_err(|_| ReadCode::ReadProtocolInvalid.as_str().to_string())?;
                        if attribute.key.as_ref().eq_ignore_ascii_case("NAME") {
                            attribute_name = Some(
                                attribute
                                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .map_err(|_| {
                                        ReadCode::ReadProtocolInvalid.as_str().to_string()
                                    })?
                                    .into_owned(),
                            );
                        }
                    }
                    current = Some(BTreeMap::new());
                }
                path.push(tag.clone());
                buffer.open(&tag);
            }
            Ok(quick_xml::events::Event::Text(text)) => {
                buffer.push(&decoded_agent_text(text).map_err(|code| code.as_str().to_string())?);
            }
            // See the identical arm in `agent_lab_import.rs`'s
            // `parse_voucher_readback_nested`: quick_xml delivers an entity
            // reference (`&amp;`, ...) as its own `GeneralRef` event, not
            // inline within `Text`. Without this arm it is silently dropped
            // by the catch-all below -- the exact 2026-09-14 rehearsal bug
            // that read "Duties & Taxes" back as "Duties  Taxes". Both event
            // kinds feed one buffer, so a value split across them is rejoined.
            Ok(quick_xml::events::Event::GeneralRef(reference)) => {
                buffer.push(
                    &decoded_agent_reference(reference)
                        .map_err(|code| code.as_str().to_string())?,
                );
            }
            // Tally splits a scalar across CDATA too: the production parser's
            // `scalar_content_preserves_cdata_and_rejects_nested_markup` pins
            // `<AMOUNT><![CDATA[-101.01]]></AMOUNT>` and `-101<![CDATA[.]]>01`
            // as having to read identically to the plain text. Dropped here,
            // the first yields nothing and the second yields `-10101` -- a
            // wrong number that still looks like one. Same buffer, so a value
            // split across Text, GeneralRef and CDATA rejoins in order.
            Ok(quick_xml::events::Event::CData(text)) => {
                buffer.push(&text);
            }
            Ok(quick_xml::events::Event::Empty(_)) => buffer.abandon(),
            Ok(quick_xml::events::Event::End(event)) => {
                let end = event.name().as_ref().to_ascii_uppercase();
                // A field belongs to the row when its parent chain is exactly
                // COLLECTION_PREFIX + [row_tag]; `path` still holds the closing
                // element, so the parent chain is everything before it.
                if let Some((field, value)) = buffer.close(&end) {
                    let is_row_field = path.len() == 6
                        && path[..4] == ["ENVELOPE", "BODY", "DATA", "COLLECTION"]
                        && path[4] == row_tag;
                    if is_row_field {
                        if let Some(row) = current.as_mut() {
                            append_agent_text(row, &field, value);
                        }
                    }
                }
                if path.last().map(String::as_str) == Some(end.as_str())
                    && end == row_tag
                    && path.len() == 5
                {
                    if let Some(mut row) = current.take() {
                        if let Some(name) = attribute_name.take() {
                            row.entry("NAME".to_string()).or_insert(name);
                        }
                        rows.push(row);
                    }
                }
                if path.pop().as_deref() != Some(end.as_str()) {
                    return Err(ReadCode::ReadProtocolInvalid.as_str().to_string());
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return Err(ReadCode::ReadProtocolInvalid.as_str().to_string()),
        }
    }
    Ok(rows)
}

fn optional_field(row: &BTreeMap<String, String>, key: &str) -> Value {
    row.get(key)
        .filter(|value| !value.trim().is_empty())
        .map(|value| Value::String(value.clone()))
        .unwrap_or(Value::Null)
}

/// A master name that is not the row's own name (a parent group, a base unit, a godown, a stock
/// item on a voucher entry), marked as a party name like the row names are, so that masking reaches
/// it wherever it appears (#999): a unit masked in `units` is not in the clear as a `base_unit`.
fn optional_name_field(row: &BTreeMap<String, String>, key: &str) -> Value {
    row.get(key)
        .filter(|value| !value.trim().is_empty())
        .map_or(Value::Null, |value| json!(party_name(value.clone())))
}

fn lab_master_json(kind: LabMasterKind, row: &BTreeMap<String, String>) -> Value {
    match kind {
        LabMasterKind::Unit => json!({
            "name": party_name(row.get("NAME").cloned().unwrap_or_default()),
            "is_simple_unit": optional_field(row, "ISSIMPLEUNIT"),
            "decimal_places": optional_field(row, "DECIMALPLACES"),
        }),
        LabMasterKind::Godown | LabMasterKind::StockGroup => json!({
            "name": party_name(row.get("NAME").cloned().unwrap_or_default()),
            "parent": optional_name_field(row, "PARENT"),
        }),
        LabMasterKind::StockItem => json!({
            "name": party_name(row.get("NAME").cloned().unwrap_or_default()),
            "parent": optional_name_field(row, "PARENT"),
            "base_unit": optional_name_field(row, "BASEUNITS"),
            "opening_qty": optional_field(row, "OPENINGBALANCE"),
            "opening_rate": optional_field(row, "OPENINGRATE"),
            "opening_value": optional_field(row, "OPENINGVALUE"),
            // GST/HSN fields as returned, unclassified -- no signed
            // compatibility evidence exists for these on any Tally
            // release/mode yet (unlike the ledger GST duty-head vocabulary,
            // which protocol reference §8.3 confirms is live-capture backed).
            "gst_applicable": optional_field(row, "GSTAPPLICABLE"),
            "gst_type_of_supply": optional_field(row, "GSTTYPEOFSUPPLY"),
            "hsn_code": optional_field(row, "HSNCODE"),
            "gst_hsn_name": optional_field(row, "GSTHSNNAME"),
        }),
    }
}

// ---------------------------------------------------------------------------
// Inventory entries per voucher, windowed
// ---------------------------------------------------------------------------

/// True when `path` (the currently open element stack, most-recent last)
/// equals `expected` exactly.
fn path_is(path: &[String], expected: &[&str]) -> bool {
    path.len() == expected.len() && path.iter().zip(expected).all(|(a, b)| a == b)
}

const COLLECTION_PREFIX: [&str; 4] = ["ENVELOPE", "BODY", "DATA", "COLLECTION"];
const VOUCHER_PREFIX: [&str; 5] = ["ENVELOPE", "BODY", "DATA", "COLLECTION", "VOUCHER"];
const ENTRY_PREFIX: [&str; 6] = [
    "ENVELOPE",
    "BODY",
    "DATA",
    "COLLECTION",
    "VOUCHER",
    "ALLINVENTORYENTRIES.LIST",
];
const BATCH_PREFIX: [&str; 7] = [
    "ENVELOPE",
    "BODY",
    "DATA",
    "COLLECTION",
    "VOUCHER",
    "ALLINVENTORYENTRIES.LIST",
    "BATCHALLOCATIONS.LIST",
];

/// Parses `ALLINVENTORYENTRIES.LIST` (with an optional nested
/// `BATCHALLOCATIONS.LIST`) per voucher, mirroring the two-level nesting
/// already proven for `ALLLEDGERENTRIES.LIST`/`BILLALLOCATIONS.LIST`
/// (`agent_voucher_parse.rs`). Rows carry a lower-case `date` field so the
/// shared `window_honoured` check can be reused unmodified.
fn parse_lab_inventory_vouchers(xml: &str) -> Result<Vec<Value>, String> {
    let marked = mark_agent_xml(xml);
    let xml = marked.as_ref();
    validate_agent_envelope(xml).map_err(|code| code.as_str().to_string())?;
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut path: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    let mut voucher: Option<BTreeMap<String, String>> = None;
    let mut entry: Option<BTreeMap<String, String>> = None;
    let mut batch: Option<BTreeMap<String, String>> = None;
    let mut entries: Vec<Value> = Vec::new();
    let mut batches: Vec<Value> = Vec::new();
    let mut buffer = LabTextBuffer::default();
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(event)) => {
                let tag = event.name().as_ref().to_ascii_uppercase();
                // `path` is the parent chain of the element about to open.
                if path_is(&path, &COLLECTION_PREFIX) {
                    if tag != "VOUCHER" {
                        return Err(ReadCode::ReadProtocolInvalid.as_str().to_string());
                    }
                    voucher = Some(BTreeMap::new());
                    entries.clear();
                } else if path_is(&path, &VOUCHER_PREFIX) && tag == "ALLINVENTORYENTRIES.LIST" {
                    entry = Some(BTreeMap::new());
                    batches.clear();
                } else if path_is(&path, &ENTRY_PREFIX) && tag == "BATCHALLOCATIONS.LIST" {
                    batch = Some(BTreeMap::new());
                }
                path.push(tag.clone());
                buffer.open(&tag);
            }
            Ok(quick_xml::events::Event::Text(text)) => {
                buffer.push(&decoded_agent_text(text).map_err(|code| code.as_str().to_string())?);
            }
            // Same entity-reference gap as `parse_lab_master_rows` above; both
            // event kinds feed one buffer so a value split across them rejoins.
            Ok(quick_xml::events::Event::GeneralRef(reference)) => {
                buffer.push(
                    &decoded_agent_reference(reference)
                        .map_err(|code| code.as_str().to_string())?,
                );
            }
            // Tally splits a scalar across CDATA too: the production parser's
            // `scalar_content_preserves_cdata_and_rejects_nested_markup` pins
            // `<AMOUNT><![CDATA[-101.01]]></AMOUNT>` and `-101<![CDATA[.]]>01`
            // as having to read identically to the plain text. Dropped here,
            // the first yields nothing and the second yields `-10101` -- a
            // wrong number that still looks like one. Same buffer, so a value
            // split across Text, GeneralRef and CDATA rejoins in order.
            Ok(quick_xml::events::Event::CData(text)) => {
                buffer.push(&text);
            }
            Ok(quick_xml::events::Event::Empty(_)) => buffer.abandon(),
            Ok(quick_xml::events::Event::End(event)) => {
                let end = event.name().as_ref().to_ascii_uppercase();
                // `path` still holds the closing element, so its parent chain
                // names the container the field belongs to. Resolving this at
                // `End` rather than at each text event is what keeps a
                // container's own indentation out of its siblings' values.
                if let Some((field, value)) = buffer.close(&end) {
                    let parent = &path[..path.len().saturating_sub(1)];
                    let row = if path_is(parent, &BATCH_PREFIX) {
                        batch.as_mut()
                    } else if path_is(parent, &ENTRY_PREFIX) {
                        entry.as_mut()
                    } else if path_is(parent, &VOUCHER_PREFIX) {
                        voucher.as_mut()
                    } else {
                        None
                    };
                    if let Some(row) = row {
                        append_agent_text(row, &field, value);
                    }
                }
                let closing_batch = end == "BATCHALLOCATIONS.LIST" && path_is(&path, &BATCH_PREFIX);
                let closing_entry =
                    end == "ALLINVENTORYENTRIES.LIST" && path_is(&path, &ENTRY_PREFIX);
                let closing_voucher = end == "VOUCHER" && path_is(&path, &VOUCHER_PREFIX);
                if closing_batch {
                    if let Some(row) = batch.take() {
                        batches.push(json!({
                            "batch": optional_field(&row, "BATCHNAME"),
                            "godown": optional_name_field(&row, "GODOWNNAME"),
                            "actual_qty": optional_field(&row, "ACTUALQTY"),
                            "billed_qty": optional_field(&row, "BILLEDQTY"),
                            "amount": optional_field(&row, "AMOUNT"),
                        }));
                    }
                }
                if closing_entry {
                    if let Some(row) = entry.take() {
                        let mut json_entry = json!({
                            "stock_item": optional_name_field(&row, "STOCKITEMNAME"),
                            "rate": optional_field(&row, "RATE"),
                            "amount": optional_field(&row, "AMOUNT"),
                            "actual_qty": optional_field(&row, "ACTUALQTY"),
                            "billed_qty": optional_field(&row, "BILLEDQTY"),
                            "godown": optional_name_field(&row, "GODOWNNAME"),
                        });
                        if !batches.is_empty() {
                            json_entry["batch_allocations"] = Value::Array(batches.clone());
                        }
                        entries.push(json_entry);
                        batches.clear();
                    }
                }
                if closing_voucher {
                    if let Some(row) = voucher.take() {
                        let date = row.get("DATE").cloned().unwrap_or_default();
                        rows.push(json!({
                            "date": date,
                            "voucher_number": optional_field(&row, "VOUCHERNUMBER"),
                            "voucher_type": optional_field(&row, "VOUCHERTYPENAME"),
                            "party": row.get("PARTYLEDGERNAME").cloned().map(party_name),
                            "guid": optional_field(&row, "GUID"),
                            "is_cancelled": optional_field(&row, "ISCANCELLED"),
                            "inventory_entries": entries.clone(),
                        }));
                        entries.clear();
                    }
                }
                if path.pop().as_deref() != Some(end.as_str()) {
                    return Err(ReadCode::ReadProtocolInvalid.as_str().to_string());
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return Err(ReadCode::ReadProtocolInvalid.as_str().to_string()),
        }
    }
    Ok(rows)
}

// ---------------------------------------------------------------------------
// The tool: lab_read_inventory
// ---------------------------------------------------------------------------

pub(super) async fn lab_read_inventory(
    server: &Server,
    args: &Value,
) -> Result<ToolOutcome, ToolFailure> {
    let guid = required_string(args, "company_guid")?;
    let date = |key| -> Result<bridge_tally_core::TallyDate, ToolFailure> {
        Ok(normalized_date(required_string(args, key)?)?)
    };
    let (from, to) = (date("from")?, date("to")?);
    if from > to {
        return Err(super::failure_code::ReadCode::InvalidDateRange.into());
    }
    // Always-on lab preconditions (feature+env; §3.1). This is a read, so it
    // reads whichever company_guid the caller asks for -- it does not require
    // that company to be BRIDGE_LAB_TARGET_GUID, nor that the target be the
    // one currently loaded; that stronger loaded-company/deny-list guard is
    // scoped to a write batch (see `admit_lab_target`).
    require_lab_read_guards(server)?;
    let (company, identity, mut evidence) = server.verified_company(guid).await?;
    let result: Result<ToolOutcome, ToolFailure> = async {
        let mut masters = serde_json::Map::new();
        for kind in LabMasterKind::ALL {
            let (xml, read_evidence) =
                lab_dated_master_read(server, &identity, "lab_read_inventory.masters", |period| {
                    lab_master_collection_read(identity.display_name(), kind, period)
                })
                .await?;
            evidence = combine_evidence(evidence.clone(), read_evidence);
            let rows = parse_lab_master_rows(&xml, kind.tally_type())
                .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
            let items = rows
                .iter()
                .map(|row| lab_master_json(kind, row))
                .collect::<Vec<_>>();
            masters.insert(kind.result_key().to_string(), Value::Array(items));
        }

        let voucher_request = lab_inventory_vouchers_read(identity.company_name(), &from, &to);
        let (voucher_xml, voucher_evidence) = lab_post_read(
            server,
            &identity,
            "lab_read_inventory.vouchers",
            voucher_request,
        )
        .await?;
        evidence = combine_evidence(evidence.clone(), voucher_evidence);
        let rows = parse_lab_inventory_vouchers(&voucher_xml)
            .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
        if !window_honoured(&rows, from.as_str(), to.as_str()) {
            return Err(ToolFailure::from(super::failure_code::ReadCode::WindowNotHonoured)
                .with_prior_evidence(evidence.clone()));
        }
        let offset = arg_usize(args, "offset", 0)?;
        let limit = arg_positive_usize(args, "limit", server.settings.max_rows)?
            .min(server.settings.max_rows);
        let total = rows.len();
        let items = rows
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|row| redact_value(row, server.settings.redaction))
            .collect::<Vec<_>>();
        let truncated = offset.saturating_add(items.len()) < total;

        let mut result = Value::Object(masters);
        result["vouchers"] = json!({
            "items": items,
            "offset": offset,
            "total": total,
            "window_honoured": true,
            "profile": "lab_read_inventory_v1",
        });
        Ok(ToolOutcome {
            payload: json!({"company": company_json(&company, std::slice::from_ref(&company)), "result": result}),
            evidence: evidence.clone(),
            company_guid: Some(guid.to_string()),
            truncated,
        })
    }
    .await;
    result.map_err(|failure| failure.with_prior_evidence(evidence))
}

// ---------------------------------------------------------------------------
// The tool: lab_read_purchase_identity (#1904)
// ---------------------------------------------------------------------------

/// Differences listed at most, so a read that differs everywhere stays a small answer.
const MAX_IDENTITY_DIFFERENCES: usize = 100;

/// The widest window this tool reads, in days: both reads go out whole, unplanned, where the
/// production read would plan a heavy window from a census and divide it, so the tool stays on
/// windows the production read sends whole on a lab book.
const MAX_IDENTITY_WINDOW_DAYS: usize = 31;

/// Where two parsed reads of one window differ, keyed by the voucher's GUID (the parser refuses a
/// repeated or missing one): a GUID one read has and the other lacks, and every row field whose
/// value differs (`amounts` holds each entry's ledger, amount and side and its bill allocations).
/// Only the fields the parser keeps are compared. Only the field's name is listed, never its
/// values, which can be names from the book: the values are in the exchange this tool persists on
/// the lab machine.
fn purchase_identity_differences(agent: &[Value], narrow: &[Value]) -> Vec<Value> {
    // The opt-in entry details a `vouchers` call can ask for (bank allocations, goods lines, GST
    // details) are not part of the identity compared: the narrow read never asks for them.
    let identity_only = |row: &Value| {
        let mut row = row.clone();
        if let Some(entries) = row["amounts"].as_array_mut() {
            for entry in entries.iter_mut().filter_map(Value::as_object_mut) {
                for key in [
                    "bank_allocations",
                    "bank_allocations_unreadable",
                    "goods_lines",
                    "goods_lines_unreadable",
                    "gst_details",
                    "gst_details_unreadable",
                ] {
                    entry.remove(key);
                }
            }
        }
        row
    };
    let by_guid = |rows: &[Value]| {
        rows.iter()
            .filter_map(|row| Some((row["guid"].as_str()?.to_string(), identity_only(row))))
            .collect::<BTreeMap<_, _>>()
    };
    let (agent, narrow) = (by_guid(agent), by_guid(narrow));
    let guids = agent
        .keys()
        .chain(narrow.keys())
        .collect::<std::collections::BTreeSet<_>>();
    let mut out = Vec::new();
    for guid in guids {
        match (agent.get(guid), narrow.get(guid)) {
            (Some(_), None) => out.push(json!({"guid": guid, "only_in": "agent"})),
            (None, Some(_)) => out.push(json!({"guid": guid, "only_in": "narrow"})),
            (Some(left), Some(right)) => {
                let fields = left
                    .as_object()
                    .into_iter()
                    .chain(right.as_object())
                    .flat_map(|row| row.keys())
                    .collect::<std::collections::BTreeSet<_>>();
                for field in fields {
                    if left.get(field) != right.get(field) {
                        out.push(json!({"guid": guid, "field": field}));
                    }
                }
            }
            (None, None) => {}
        }
    }
    out
}

/// One read's size: its rows and the characters of its decoded answer (the whole answer, envelope
/// included; the wire carries it as UTF-16), per row.
fn identity_read_size(xml: &str, rows: usize) -> Value {
    let chars = xml.chars().count();
    json!({
        "rows": rows,
        "response_chars": chars,
        "response_chars_per_row": (rows > 0).then(|| chars / rows),
    })
}

/// Whether `from..=to` spans at most [`MAX_IDENTITY_WINDOW_DAYS`] days.
fn identity_window_fits(
    from: &bridge_tally_core::TallyDate,
    to: &bridge_tally_core::TallyDate,
) -> bool {
    let mut day = from.clone();
    for _ in 1..MAX_IDENTITY_WINDOW_DAYS {
        if &day >= to {
            return true;
        }
        match day.next_day() {
            Ok(next) => day = next,
            Err(_) => return false,
        }
    }
    &day >= to
}

/// LAB-ONLY: the candidate narrow read for a supplier invoice already in the books (#1904), sent
/// beside the agent read it would replace, on the same window, through the same dispatch path, and
/// compared field by field after the same parser. It writes nothing.
pub(super) async fn lab_read_purchase_identity(
    server: &Server,
    args: &Value,
) -> Result<ToolOutcome, ToolFailure> {
    let guid = required_string(args, "company_guid")?;
    let date = |key| -> Result<bridge_tally_core::TallyDate, ToolFailure> {
        Ok(normalized_date(required_string(args, key)?)?)
    };
    let (from, to) = (date("from")?, date("to")?);
    if from > to {
        return Err(super::failure_code::ReadCode::InvalidDateRange.into());
    }
    if !identity_window_fits(&from, &to) {
        return Err(LabToolCode::IdentityWindowTooWide
            .as_str()
            .to_string()
            .into());
    }
    require_lab_read_guards(server)?;
    let (company, identity, mut evidence) = server.verified_company(guid).await?;
    let result: Result<ToolOutcome, ToolFailure> = async {
        let mut reads = Vec::new();
        for (label, request) in [
            (
                "lab_read_purchase_identity.agent",
                lab_agent_class_vouchers_read(identity.company_name(), &from, &to),
            ),
            (
                "lab_read_purchase_identity.narrow",
                lab_purchase_identity_vouchers_read(identity.company_name(), &from, &to),
            ),
        ] {
            let (xml, read_evidence) = lab_post_read(server, &identity, label, request).await?;
            evidence = combine_evidence(evidence.clone(), read_evidence);
            // A refusal of the narrow answer by the parser is a finding of this tool, not a
            // failure of it: it is returned beside the agent read's size.
            let parsed = parse_agent_rows(&xml, identity.company_guid());
            if let Ok(rows) = &parsed {
                if !window_honoured(rows, from.as_str(), to.as_str()) {
                    return Err(ToolFailure::from(super::failure_code::ReadCode::WindowNotHonoured)
                        .with_prior_evidence(evidence.clone()));
                }
            }
            reads.push((xml, parsed));
        }
        let (narrow_xml, narrow) = reads.pop().expect("two reads");
        let (agent_xml, agent) = reads.pop().expect("two reads");
        let agent =
            agent.map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
        // Each read's window was checked against its own rows; a refused narrow answer was not.
        let mut agent_size = identity_read_size(&agent_xml, agent.len());
        agent_size["window_honoured"] = json!(true);
        let mut result = json!({
            "profile": "lab_read_purchase_identity_v1",
            "agent": agent_size,
        });
        match narrow {
            Err(code) => {
                result["narrow"] = json!({"refused": code.as_str()});
            }
            Ok(narrow) => {
                let differences = purchase_identity_differences(&agent, &narrow);
                let mut narrow_size = identity_read_size(&narrow_xml, narrow.len());
                narrow_size["window_honoured"] = json!(true);
                result["narrow"] = narrow_size;
                // Two empty answers agree vacuously: no voucher was compared.
                result["inconclusive"] = json!(agent.is_empty() && narrow.is_empty());
                result["differences"] = json!({
                    "total": differences.len(),
                    "listed": differences.iter().take(MAX_IDENTITY_DIFFERENCES).collect::<Vec<_>>(),
                    "listed_truncated": differences.len() > MAX_IDENTITY_DIFFERENCES,
                });
            }
        }
        Ok(ToolOutcome {
            payload: json!({"company": company_json(&company, std::slice::from_ref(&company)), "result": result}),
            evidence: evidence.clone(),
            company_guid: Some(guid.to_string()),
            truncated: false,
        })
    }
    .await;
    result.map_err(|failure| failure.with_prior_evidence(evidence))
}

// ---------------------------------------------------------------------------

// The tool: lab_voucher_key_probe (#685)
// ---------------------------------------------------------------------------

/// The voucher method the probe's day-window formula compares with its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProbeTerm {
    /// A voucher's own GUID: the control, measured to select one voucher
    /// (protocol reference 9.15).
    Guid,
    /// `$RemoteID`: the question is whether it holds the client REMOTEID a
    /// native post sent, which no read has returned so far (9.3).
    RemoteId,
}

impl ProbeTerm {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "guid" => Ok(Self::Guid),
            "remote_id" => Ok(Self::RemoteId),
            _ => Err(LabToolCode::ProbeTermInvalid.as_str().to_string()),
        }
    }

    fn method(self) -> &'static str {
        match self {
            Self::Guid => "$GUID",
            Self::RemoteId => "$RemoteID",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Guid => "guid",
            Self::RemoteId => "remote_id",
        }
    }
}

/// A key the probe may compare: a lowercase UUID (the REMOTEID a native post
/// minted), optionally followed by `-` and eight hex digits (a voucher's GUID:
/// its company's GUID and its MasterID). The key lands inside a quoted TDL
/// literal, which XML escaping cannot protect (#861), so it is admitted only
/// from hex digits and hyphens in those groups (AGENTS.md P7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProbeKey(String);

impl ProbeKey {
    pub(super) fn new(value: &str) -> Result<Self, String> {
        let groups = value.split('-').collect::<Vec<_>>();
        let lengths: &[usize] = match groups.len() {
            5 => &[8, 4, 4, 4, 12],
            6 => &[8, 4, 4, 4, 12, 8],
            _ => return Err(LabToolCode::ProbeKeyInvalid.as_str().to_string()),
        };
        let admitted = groups.iter().zip(lengths).all(|(group, &length)| {
            group.len() == length
                && group
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        });
        admitted
            .then(|| Self(value.to_string()))
            .ok_or_else(|| LabToolCode::ProbeKeyInvalid.as_str().to_string())
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

/// One day's vouchers whose `term` equals `key`, with the voucher's
/// `$RemoteID` computed beside its identity, so one answer shows both whether
/// the filter selected a voucher and what that method holds for it. The
/// collection's ID is its name, and the day is a `TallyDate`.
pub(super) fn render_lab_voucher_key_probe(
    company: &str,
    day: &bridge_tally_core::TallyDate,
    term: ProbeTerm,
    key: &ProbeKey,
) -> Result<String, String> {
    let company = ValidatedCompanyName::new(company.to_string())
        .map_err(|_| CompanyReadCode::NameInvalid.as_str().to_string())?;
    let (day, method, key) = (day.as_str(), term.method(), key.as_str());
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            r#"<SVFROMDATE TYPE="Date">{day}</SVFROMDATE><SVTODATE TYPE="Date">{day}</SVTODATE>"#
        ),
    );
    Ok(format!(
        r#"<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Lab Voucher Key Probe</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeLabKeyProbe">$Date &gt;= $$Date:"{day}" AND $Date &lt;= $$Date:"{day}" AND {method} = "{key}"</SYSTEM><COLLECTION NAME="Bridge Lab Voucher Key Probe" ISMODIFY="No"><TYPE>Voucher</TYPE><FETCH>DATE,VOUCHERTYPENAME,GUID,MASTERID,ALTERID,ISCANCELLED,ISOPTIONAL</FETCH><COMPUTE>BRIDGEREMOTEID:$RemoteID</COMPUTE><FILTERS>BridgeLabKeyProbe</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"#
    ))
}

/// The probe's answer. Only a row with a GUID is counted as a voucher: an
/// earlier `$RemoteID` probe answered one empty `VOUCHER` whatever it asked,
/// which must never read as a match (AGENTS.md P5).
fn key_probe_result(
    term: ProbeTerm,
    key: &ProbeKey,
    day: &bridge_tally_core::TallyDate,
    rows: &[BTreeMap<String, String>],
) -> Value {
    let identified = rows
        .iter()
        .filter(|row| row.get("GUID").is_some_and(|guid| !guid.trim().is_empty()))
        .collect::<Vec<_>>();
    let vouchers = identified
        .iter()
        .take(KEY_PROBE_LISTED)
        .map(|row| {
            let remote_id = row.get("BRIDGEREMOTEID").map(|value| value.trim());
            json!({
                "guid": optional_field(row, "GUID"),
                "master_id": optional_field(row, "MASTERID"),
                "alter_id": optional_field(row, "ALTERID"),
                "date": optional_field(row, "DATE"),
                "voucher_type": optional_field(row, "VOUCHERTYPENAME"),
                "cancelled": optional_field(row, "ISCANCELLED"),
                "optional": optional_field(row, "ISOPTIONAL"),
                "remote_id": optional_field(row, "BRIDGEREMOTEID"),
                "remote_id_equals_key": remote_id
                    .is_some_and(|remote_id| remote_id.eq_ignore_ascii_case(key.as_str())),
                "remote_id_equals_guid": remote_id.is_some_and(|remote_id| {
                    row.get("GUID")
                        .is_some_and(|guid| guid.trim().eq_ignore_ascii_case(remote_id))
                }),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "term": term.name(),
        "key": key.as_str(),
        "date": day.as_str(),
        "vouchers_with_guid": identified.len(),
        "rows_without_guid": rows.len() - identified.len(),
        "vouchers": vouchers,
        "profile": "lab_voucher_key_probe_v1",
    })
}

/// The probe reads only `BRIDGE_LAB_TARGET_GUID`'s company: a request shape
/// not yet observed is sent to the book the lab set aside for it, never to
/// another company loaded on the lab's port.
fn probe_target_admitted(config: &LabGuardConfig, company_guid: &str) -> Result<(), String> {
    company_guid
        .trim()
        .eq_ignore_ascii_case(&config.target_guid)
        .then_some(())
        .ok_or_else(|| LabToolCode::ProbeCompanyNotTarget.as_str().to_string())
}

/// The vouchers a probe answer lists; the count covers them all.
const KEY_PROBE_LISTED: usize = 20;

pub(super) async fn lab_voucher_key_probe(
    server: &Server,
    args: &Value,
) -> Result<ToolOutcome, ToolFailure> {
    let guid = required_string(args, "company_guid")?;
    let day = normalized_date(required_string(args, "date")?)?;
    let term = ProbeTerm::parse(required_string(args, "term")?)?;
    let key = ProbeKey::new(required_string(args, "key")?)?;
    // A read, with the always-on lab preconditions; unlike `lab_read_inventory`
    // it reads only the lab's target company, since its request is a new shape.
    let config = require_lab_read_guards(server)?;
    probe_target_admitted(&config, guid)?;
    let (company, identity, evidence) = server.verified_company(guid).await?;
    let request = lab_voucher_key_probe_read(identity.display_name(), &day, term, &key)
        .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
    let (xml, read_evidence) = lab_post_read(server, &identity, "lab_voucher_key_probe", request)
        .await
        .map_err(|failure| failure.with_prior_evidence(evidence.clone()))?;
    let evidence = combine_evidence(evidence, read_evidence);
    let rows = parse_lab_master_rows(&xml, "VOUCHER")
        .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
    Ok(ToolOutcome {
        payload: json!({
            "company": company_json(&company, std::slice::from_ref(&company)),
            "result": key_probe_result(term, &key, &day, &rows),
        }),
        evidence,
        company_guid: Some(guid.to_string()),
        truncated: false,
    })
}

// ---------------------------------------------------------------------------
// Tests -- synthetic fixtures only (BRIDGE CORPUS GST-style shapes), no
// client data, and no live Tally connection.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET_GUID: &str = "89b0cc46-e3b8-4809-8fc7-e29eb2ae547d";
    const DENY_GUID_1: &str = "2864b4ac-e5a3-4efc-9d2b-7593928d8f8b";
    const DENY_GUID_2: &str = "a0f82923-3d25-4757-80e0-4fa786e34610";

    /// `std::env::set_var`/`remove_var` are process-wide, so any test that
    /// touches real env vars (as opposed to `LabGuardConfig::from_values`,
    /// which takes plain strings) must serialize against every other such
    /// test in this module -- otherwise two tests racing on the same
    /// process env corrupt each other's reads under parallel test threads.
    static ENV_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_env() -> std::sync::MutexGuard<'static, ()> {
        ENV_MUTEX
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// A kept audit read is admitted only for the lab's target company, in
    /// any case; any other company, a denied one included, is refused.
    #[test]
    fn only_the_lab_target_keeps_its_audit_read() {
        let config =
            LabGuardConfig::from_values(TARGET_GUID, &format!("{DENY_GUID_1},{DENY_GUID_2}"))
                .unwrap();
        assert!(capture_target_admitted(&config, &TARGET_GUID.to_uppercase()).is_ok());
        for other in [
            DENY_GUID_1,
            DENY_GUID_2,
            "00000000-0000-4000-8000-000000000002",
        ] {
            assert_eq!(
                capture_target_admitted(&config, other),
                Err("lab_audit_read_not_target".to_string())
            );
        }
    }

    fn synthetic_unit_collection() -> String {
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<UNIT NAME=\"Nos\"><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>0</DECIMALPLACES></UNIT>\
<UNIT NAME=\"Kgs\"><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>3</DECIMALPLACES></UNIT>\
</COLLECTION></DATA></BODY></ENVELOPE>"
            .to_string()
    }

    fn synthetic_stock_item_collection() -> String {
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<STOCKITEM NAME=\"Sodium Bicarbonate\"><PARENT>Chemicals</PARENT><BASEUNITS>Kgs</BASEUNITS>\
<OPENINGBALANCE>100</OPENINGBALANCE><OPENINGRATE>50.00</OPENINGRATE><OPENINGVALUE>5000.00</OPENINGVALUE>\
<GSTAPPLICABLE>Applicable</GSTAPPLICABLE><HSNCODE>28362000</HSNCODE></STOCKITEM>\
</COLLECTION></DATA></BODY></ENVELOPE>"
            .to_string()
    }

    fn synthetic_inventory_voucher_collection() -> String {
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<VOUCHER><DATE>20260405</DATE><VOUCHERNUMBER>1</VOUCHERNUMBER><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>\
<PARTYLEDGERNAME>Fixture Acid &amp; Chemicals</PARTYLEDGERNAME><GUID>fixture-guid-1</GUID><ISCANCELLED>No</ISCANCELLED>\
<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Sodium Bicarbonate</STOCKITEMNAME><RATE>55.00</RATE>\
<AMOUNT>5500.00</AMOUNT><ACTUALQTY>100</ACTUALQTY><BILLEDQTY>100</BILLEDQTY><GODOWNNAME>Main Godown</GODOWNNAME>\
</ALLINVENTORYENTRIES.LIST></VOUCHER>\
</COLLECTION></DATA></BODY></ENVELOPE>"
            .to_string()
    }

    fn synthetic_inventory_voucher_with_batch() -> String {
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<VOUCHER><DATE>20260406</DATE><VOUCHERNUMBER>2</VOUCHERNUMBER><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>\
<PARTYLEDGERNAME>Test Party</PARTYLEDGERNAME><GUID>fixture-guid-2</GUID><ISCANCELLED>No</ISCANCELLED>\
<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Sodium Bicarbonate</STOCKITEMNAME><RATE>55.00</RATE><AMOUNT>2750.00</AMOUNT>\
<BATCHALLOCATIONS.LIST><BATCHNAME>Batch-01</BATCHNAME><GODOWNNAME>Main Godown</GODOWNNAME>\
<ACTUALQTY>50</ACTUALQTY><BILLEDQTY>50</BILLEDQTY><AMOUNT>2750.00</AMOUNT></BATCHALLOCATIONS.LIST>\
</ALLINVENTORYENTRIES.LIST></VOUCHER>\
</COLLECTION></DATA></BODY></ENVELOPE>"
            .to_string()
    }

    #[test]
    fn inventory_voucher_text_reads_a_forbidden_reference_as_the_marker() {
        // No captured inventory voucher exists, so the captured atom
        // `&#4; Not Applicable` (GSTCLASS in the entry-wildcard capture) is
        // placed in this synthetic envelope's GODOWNNAME. It must read as the
        // marked form every other Bridge reader produces (§1.1(d)), not U+0004.
        let xml = synthetic_inventory_voucher_collection().replacen(
            "Main Godown",
            "&#4; Not Applicable",
            1,
        );
        let rows = parse_lab_inventory_vouchers(&xml).expect("parses");
        assert_eq!(
            rows[0]["inventory_entries"][0]["godown"],
            json!(party_name("\u{fffd}#4; Not Applicable"))
        );
    }

    #[test]
    fn lab_guard_config_requires_the_target_env_var_and_not_the_deny_list() {
        let _guard = lock_env();
        std::env::remove_var("BRIDGE_LAB_TARGET_GUID");
        std::env::remove_var("BRIDGE_LAB_DENY_GUIDS");
        assert_eq!(
            LabGuardConfig::from_env(),
            Err("lab_target_guid_required".to_string())
        );
        // #972: with the target alone, the config reads, with an empty deny list.
        std::env::set_var("BRIDGE_LAB_TARGET_GUID", TARGET_GUID);
        let config = LabGuardConfig::from_env();
        std::env::remove_var("BRIDGE_LAB_TARGET_GUID");
        assert!(config
            .expect("the target alone parses")
            .deny_guids
            .is_empty());
    }

    #[test]
    fn lab_guard_config_rejects_target_in_its_own_deny_list() {
        // Pure parsing: exercises `from_values` directly, no process env
        // touched, so this is safe under parallel test threads.
        let result =
            LabGuardConfig::from_values(TARGET_GUID, &format!("{DENY_GUID_1},{TARGET_GUID}"));
        assert_eq!(result, Err("lab_deny_guids_invalid".to_string()));
    }

    #[test]
    fn lab_guard_config_accepts_no_deny_list_and_still_checks_the_ones_it_gets() {
        // #972: the deny list may be absent. `admit_lab_target` then requires the loaded set to
        // be exactly the target.
        for absent in ["", " ", ",", " , "] {
            let config = LabGuardConfig::from_values(TARGET_GUID, absent)
                .unwrap_or_else(|code| panic!("{absent:?}: {code}"));
            assert!(config.deny_guids.is_empty(), "{absent:?}");
        }
        // A deny list that is given is still parsed strictly.
        assert_eq!(
            LabGuardConfig::from_values(TARGET_GUID, "not-a-guid"),
            Err("lab_deny_guids_invalid".to_string())
        );
        assert_eq!(
            LabGuardConfig::from_values("not-a-guid", ""),
            Err("lab_target_guid_invalid".to_string())
        );
    }

    #[test]
    fn the_loaded_set_equals_the_target_only_when_every_loaded_company_is_it() {
        let target = TARGET_GUID.to_ascii_lowercase();
        let upper = TARGET_GUID.to_ascii_uppercase();
        // Exactly the target: one company, or the same company listed twice, in any case.
        assert!(loaded_set_is_exactly_target(
            [Some(upper.as_str())],
            &target
        ));
        assert!(loaded_set_is_exactly_target(
            [Some(target.as_str()), Some(upper.as_str())],
            &target
        ));
        // Nothing loaded is not the target.
        assert!(!loaded_set_is_exactly_target(
            std::iter::empty::<Option<&str>>(),
            &target
        ));
        // Any other company, a company without a GUID, or another company beside the target.
        assert!(!loaded_set_is_exactly_target([Some(DENY_GUID_1)], &target));
        assert!(!loaded_set_is_exactly_target([None], &target));
        assert!(!loaded_set_is_exactly_target(
            [Some(target.as_str()), Some(DENY_GUID_1)],
            &target
        ));
        assert!(!loaded_set_is_exactly_target(
            [Some(target.as_str()), None],
            &target
        ));
    }

    #[test]
    fn a_write_batch_is_admitted_by_the_loaded_set_as_the_issue_says() {
        let target = TARGET_GUID.to_ascii_lowercase();
        let with_deny = LabGuardConfig::from_values(TARGET_GUID, DENY_GUID_1).unwrap();
        let without_deny = LabGuardConfig::from_values(TARGET_GUID, "").unwrap();
        // A company that is in neither list: DENY_GUID_2 is not in `with_deny` here.
        let other = DENY_GUID_2;
        let t = Some(target.as_str());
        // No deny list: admitted only while the target is the only company loaded.
        assert_eq!(loaded_set_refusal(&without_deny, &[t]), None);
        assert_eq!(
            loaded_set_refusal(&without_deny, &[t, Some(other)]),
            Some("lab_deny_guids_required")
        );
        assert_eq!(
            loaded_set_refusal(&without_deny, &[t, None]),
            Some("lab_deny_guids_required")
        );
        assert_eq!(
            loaded_set_refusal(&without_deny, &[Some(other)]),
            Some("lab_deny_guids_required")
        );
        assert_eq!(
            loaded_set_refusal(&without_deny, &[]),
            Some("lab_deny_guids_required")
        );
        // A deny list keeps the earlier rule: others may be loaded, a denied one may not.
        assert_eq!(loaded_set_refusal(&with_deny, &[t, Some(other)]), None);
        assert_eq!(loaded_set_refusal(&with_deny, &[t]), None);
        assert_eq!(
            loaded_set_refusal(&with_deny, &[t, Some(DENY_GUID_1)]),
            Some("lab_source_company_loaded")
        );
        assert_eq!(
            loaded_set_refusal(&with_deny, &[Some(other)]),
            Some("lab_target_not_loaded")
        );
        assert_eq!(
            loaded_set_refusal(&with_deny, &[]),
            Some("lab_target_not_loaded")
        );
    }

    #[test]
    fn lab_guard_config_parses_a_valid_comma_list() {
        let config =
            LabGuardConfig::from_values(TARGET_GUID, &format!(" {DENY_GUID_1} , {DENY_GUID_2} "))
                .expect("valid config parses");
        assert_eq!(config.target_guid, TARGET_GUID.to_ascii_lowercase());
        assert_eq!(config.deny_guids.len(), 2);
    }

    #[test]
    fn lab_guard_config_from_env_reads_the_real_env_vars() {
        let _guard = lock_env();
        std::env::set_var("BRIDGE_LAB_TARGET_GUID", TARGET_GUID);
        std::env::set_var("BRIDGE_LAB_DENY_GUIDS", DENY_GUID_1);
        let config = LabGuardConfig::from_env();
        std::env::remove_var("BRIDGE_LAB_TARGET_GUID");
        std::env::remove_var("BRIDGE_LAB_DENY_GUIDS");
        let config = config.expect("valid env parses");
        assert_eq!(config.target_guid, TARGET_GUID.to_ascii_lowercase());
        assert_eq!(config.deny_guids, vec![DENY_GUID_1.to_ascii_lowercase()]);
    }

    #[test]
    fn env_lab_writes_enabled_requires_exact_truthy_value() {
        let _guard = lock_env();
        // Put the variable back as it was: removing it decided another test's
        // result whenever this one ran first (#1435).
        let previous = std::env::var_os("BRIDGE_LAB_WRITES");
        std::env::remove_var("BRIDGE_LAB_WRITES");
        assert!(!env_lab_writes_enabled());
        std::env::set_var("BRIDGE_LAB_WRITES", "1");
        assert!(env_lab_writes_enabled());
        std::env::set_var("BRIDGE_LAB_WRITES", "yes");
        assert!(!env_lab_writes_enabled());
        match previous {
            Some(value) => std::env::set_var("BRIDGE_LAB_WRITES", value),
            None => std::env::remove_var("BRIDGE_LAB_WRITES"),
        }
    }

    /// With the variable set, the catalogue registers each lab tool once. The
    /// mask_parties test exempts only what registered (#1435), so this is the
    /// one test that fails if they stop registering.
    #[test]
    fn the_lab_tools_register_when_lab_writes_is_set() {
        let _guard = lock_env();
        let previous = std::env::var_os("BRIDGE_LAB_WRITES");
        std::env::set_var("BRIDGE_LAB_WRITES", "1");
        let definitions = super::super::catalog::registered_tool_definitions(true, true);
        // Restored before asserting, so a failure leaves the variable as found.
        match previous {
            Some(value) => std::env::set_var("BRIDGE_LAB_WRITES", value),
            None => std::env::remove_var("BRIDGE_LAB_WRITES"),
        }
        let names = definitions
            .as_array()
            .expect("tools")
            .iter()
            .map(|tool| tool["name"].as_str().expect("tool name"))
            .collect::<Vec<_>>();
        for lab in [
            "lab_import_masters",
            "lab_import_vouchers",
            "lab_read_inventory",
            "lab_read_purchase_identity",
            "lab_voucher_key_probe",
        ] {
            assert_eq!(
                names.iter().filter(|name| **name == lab).count(),
                1,
                "{lab} is registered once when BRIDGE_LAB_WRITES=1"
            );
        }
    }

    #[test]
    fn parses_units_from_a_synthetic_collection() {
        let rows = parse_lab_master_rows(&synthetic_unit_collection(), "Unit").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].get("NAME").unwrap(), "Nos");
        let json = lab_master_json(LabMasterKind::Unit, &rows[0]);
        assert_eq!(json["decimal_places"], "0");
    }

    #[test]
    fn parses_stock_item_opening_and_gst_hsn_fields() {
        let rows = parse_lab_master_rows(&synthetic_stock_item_collection(), "StockItem").unwrap();
        assert_eq!(rows.len(), 1);
        let json = lab_master_json(LabMasterKind::StockItem, &rows[0]);
        // The item's own name is marked as a party name, so masking reaches it (#999).
        assert_eq!(json["name"], json!(party_name("Sodium Bicarbonate")));
        assert_eq!(json["parent"], json!(party_name("Chemicals")));
        assert_eq!(json["base_unit"], json!(party_name("Kgs")));
        assert_eq!(json["opening_qty"], "100");
        assert_eq!(json["opening_rate"], "50.00");
        assert_eq!(json["opening_value"], "5000.00");
        assert_eq!(json["hsn_code"], "28362000");
    }

    #[test]
    fn master_readback_decodes_entities_in_parent_names() {
        // 2026-09-14 coordinator finding, live rehearsal: the target's
        // ledgers read back with PARENT "Duties  Taxes" / "Loans  Advances
        // (Asset)" (note the double space -- the `&amp;` entity dropped
        // entirely, not merely left literal) while production `ledger_masters`
        // against the same company correctly reported "Duties & Taxes".
        // Root cause: quick_xml delivers `&amp;` as its own `GeneralRef`
        // event, separate from the surrounding `Text` events, and this
        // parser had no arm for it.
        let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<LEDGER NAME=\"GST Paid\"><PARENT>Loans &amp; Advances (Asset)</PARENT>\
<OPENINGBALANCE>0.00</OPENINGBALANCE></LEDGER>\
<LEDGER NAME=\"Output CGST 9%\"><PARENT>Duties &amp; Taxes</PARENT>\
<TAXTYPE>GST</TAXTYPE></LEDGER>\
</COLLECTION></DATA></BODY></ENVELOPE>";
        let rows = parse_lab_master_rows(xml, "Ledger").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].get("PARENT").map(String::as_str),
            Some("Loans & Advances (Asset)")
        );
        assert_eq!(
            rows[1].get("PARENT").map(String::as_str),
            Some("Duties & Taxes")
        );
        // Never the entity literal, and never dropped to a bare double space.
        for row in &rows {
            let parent = row.get("PARENT").unwrap();
            assert!(!parent.contains("&amp;"));
            assert!(!parent.contains("  "));
        }
    }

    #[test]
    fn a_non_row_child_of_collection_is_refused() {
        let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<CMPINFO><UNIT>2</UNIT></CMPINFO></COLLECTION></DATA></BODY></ENVELOPE>";
        assert_eq!(
            parse_lab_master_rows(xml, "Unit"),
            Err("agent_read_protocol_invalid".to_string())
        );
    }

    #[test]
    fn parses_inventory_entries_per_voucher_and_honours_the_window() {
        let rows = parse_lab_inventory_vouchers(&synthetic_inventory_voucher_collection()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["date"], "20260405");
        assert_eq!(rows[0]["voucher_number"], "1");
        let entries = rows[0]["inventory_entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0]["stock_item"],
            json!(party_name("Sodium Bicarbonate"))
        );
        assert_eq!(entries[0]["actual_qty"], "100");
        assert_eq!(entries[0]["godown"], json!(party_name("Main Godown")));
        assert!(window_honoured(&rows, "20260401", "20260430"));
        assert!(!window_honoured(&rows, "20260401", "20260404"));
    }

    #[test]
    fn parses_nested_batch_allocations_under_an_inventory_entry() {
        let rows = parse_lab_inventory_vouchers(&synthetic_inventory_voucher_with_batch()).unwrap();
        assert_eq!(rows.len(), 1);
        let entries = rows[0]["inventory_entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        let batches = entries[0]["batch_allocations"].as_array().unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0]["batch"], "Batch-01");
        assert_eq!(batches[0]["godown"], json!(party_name("Main Godown")));
        assert_eq!(batches[0]["actual_qty"], "50");
    }

    #[test]
    fn a_non_voucher_child_of_collection_is_refused_for_inventory_vouchers() {
        let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<CMPINFO><VOUCHER>2</VOUCHER></CMPINFO></COLLECTION></DATA></BODY></ENVELOPE>";
        assert_eq!(
            parse_lab_inventory_vouchers(xml),
            Err("agent_read_protocol_invalid".to_string())
        );
    }

    /// Builds one inventory response twice over. `separator` is what the
    /// gateway puts between sibling elements: `""` for a compact response and a
    /// CRLF indent for a pretty-printed one. Both are shapes the real gateway
    /// returns -- the captured `units` collection is compact while the captured
    /// inventory days are indented -- and bridge#379 only ever reproduced on the
    /// indented one, which is why every fixture here predating it was compact.
    ///
    /// Synthetic throughout: the captured payloads that established this shape
    /// are from the client book and stay out of the repository.
    fn synthetic_inventory_vouchers(count: usize, separator: &str) -> String {
        let mut parts: Vec<String> = [
            "<ENVELOPE>",
            "<HEADER>",
            "<STATUS>1</STATUS>",
            "</HEADER>",
            "<BODY>",
            "<DATA>",
            "<COLLECTION>",
        ]
        .iter()
        .map(|part| part.to_string())
        .collect();
        for index in 1..=count {
            parts.extend([
                "<VOUCHER>".to_string(),
                format!("<DATE>2026040{index}</DATE>"),
                // A self-closing element arrives as `Event::Empty`. It never
                // updated the old `current_tag`, so the stale tag before it
                // went on absorbing every indentation run that followed; one
                // captured inventory entry holds 274 of these.
                "<NARRATION/>".to_string(),
                format!("<VOUCHERNUMBER>{index}</VOUCHERNUMBER>"),
                "<VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>".to_string(),
                // Entity reference: quick_xml splits this across Text and
                // GeneralRef events, which must rejoin into one value.
                "<PARTYLEDGERNAME>Fixture Supplies &amp; Co</PARTYLEDGERNAME>".to_string(),
                format!("<GUID>fixture-guid-{index}</GUID>"),
                "<ISCANCELLED>No</ISCANCELLED>".to_string(),
                "<ALLINVENTORYENTRIES.LIST>".to_string(),
                "<STOCKITEMNAME>Sodium Bicarbonate</STOCKITEMNAME>".to_string(),
                "<ACTIVEFROM/>".to_string(),
                "<ACTIVETO/>".to_string(),
                "<RATE>80.00/Kgs</RATE>".to_string(),
                "<AMOUNT>-8000.00</AMOUNT>".to_string(),
                "<ACTUALQTY> 100.000 Kgs</ACTUALQTY>".to_string(),
                "<BILLEDQTY> 100.000 Kgs</BILLEDQTY>".to_string(),
                // The entry names a godown and so does each batch under it.
                // That pair is what read back as "Main Location\r\n      ":
                // the whitespace closing the batch landed on the entry's own
                // field, because the tag that had just closed was still live.
                "<GODOWNNAME>Main Location</GODOWNNAME>".to_string(),
                "<BATCHALLOCATIONS.LIST>".to_string(),
                "<BATCHNAME>Batch-01</BATCHNAME>".to_string(),
                "<GODOWNNAME>Main Location</GODOWNNAME>".to_string(),
                "<ACTUALQTY> 60.000 Kgs</ACTUALQTY>".to_string(),
                "<BILLEDQTY> 60.000 Kgs</BILLEDQTY>".to_string(),
                "<AMOUNT>-4800.00</AMOUNT>".to_string(),
                // A third level of nesting, as real purchases carry. Nothing
                // inside it may reach the batch or the entry.
                "<ACCOUNTINGALLOCATIONS.LIST>".to_string(),
                "<LEDGERNAME>Sales Account</LEDGERNAME>".to_string(),
                "<AMOUNT>-4800.00</AMOUNT>".to_string(),
                "</ACCOUNTINGALLOCATIONS.LIST>".to_string(),
                "</BATCHALLOCATIONS.LIST>".to_string(),
                // One stock item split across two batches in two godowns.
                "<BATCHALLOCATIONS.LIST>".to_string(),
                "<BATCHNAME>Batch-02</BATCHNAME>".to_string(),
                "<GODOWNNAME>Second Location</GODOWNNAME>".to_string(),
                "<ACTUALQTY> 40.000 Kgs</ACTUALQTY>".to_string(),
                "<BILLEDQTY> 40.000 Kgs</BILLEDQTY>".to_string(),
                "<AMOUNT>-3200.00</AMOUNT>".to_string(),
                "</BATCHALLOCATIONS.LIST>".to_string(),
                "</ALLINVENTORYENTRIES.LIST>".to_string(),
                "</VOUCHER>".to_string(),
            ]);
        }
        parts.extend(
            ["</COLLECTION>", "</DATA>", "</BODY>", "</ENVELOPE>"]
                .iter()
                .map(|part| part.to_string()),
        );
        parts.join(separator)
    }

    const INDENT: &str = "\r\n      ";

    /// Mirrors the captured `units` collection: Tally names the unit in the
    /// row's `NAME=` attribute *and* repeats it in a `<NAME>` child element.
    fn synthetic_unit_collection_with_name_elements(separator: &str) -> String {
        let parts = [
            "<ENVELOPE>",
            "<HEADER>",
            "<STATUS>1</STATUS>",
            "</HEADER>",
            "<BODY>",
            "<DATA>",
            "<COLLECTION>",
            "<UNIT NAME=\"Kgs\" RESERVEDNAME=\"\">",
            "<ACTIVEFROM/>",
            "<ACTIVETO/>",
            "<NAME>Kgs</NAME>",
            "<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>",
            "<DECIMALPLACES>3</DECIMALPLACES>",
            // A nested container: its own indentation must not become a field
            // of the unit, and neither must its children's values.
            "<REPORTINGUQCDETAILS.LIST>",
            "<APPLICABLEFROM>20250401</APPLICABLEFROM>",
            "<REPORTINGUQCNAME>KGS</REPORTINGUQCNAME>",
            "</REPORTINGUQCDETAILS.LIST>",
            "</UNIT>",
            // No `<NAME>` child at all: the attribute has to stand in for it.
            "<UNIT NAME=\"Nos\" RESERVEDNAME=\"\">",
            "<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>",
            "<DECIMALPLACES>0</DECIMALPLACES>",
            "</UNIT>",
            "</COLLECTION>",
            "</DATA>",
            "</BODY>",
            "</ENVELOPE>",
        ];
        parts.join(separator)
    }

    #[test]
    fn a_unit_name_element_does_not_double_the_name_attribute() {
        // bridge#379: `<UNIT NAME="Kgs"><NAME>Kgs</NAME>` seeded the row from
        // the attribute and then appended the element onto it, reading back as
        // "KgsKgs". The element is authoritative; the attribute is a fallback.
        for separator in ["", INDENT] {
            let xml = synthetic_unit_collection_with_name_elements(separator);
            let rows = parse_lab_master_rows(&xml, "Unit").unwrap();
            assert_eq!(rows.len(), 2, "separator {separator:?}");
            assert_eq!(rows[0].get("NAME").map(String::as_str), Some("Kgs"));
            assert_eq!(rows[0].get("DECIMALPLACES").map(String::as_str), Some("3"));
            // The attribute still stands in where no element supplies a name.
            assert_eq!(rows[1].get("NAME").map(String::as_str), Some("Nos"));
            assert_eq!(
                lab_master_json(LabMasterKind::Unit, &rows[0])["name"],
                json!(party_name("Kgs"))
            );
            assert_eq!(
                lab_master_json(LabMasterKind::Unit, &rows[1])["name"],
                json!(party_name("Nos"))
            );
        }
    }

    #[test]
    fn an_indented_master_row_keeps_nested_containers_out_of_its_fields() {
        let xml = synthetic_unit_collection_with_name_elements(INDENT);
        let rows = parse_lab_master_rows(&xml, "Unit").unwrap();
        for (key, value) in &rows[0] {
            assert!(
                !value.contains('\r') && !value.contains('\n'),
                "{key} carries an indentation fragment: {value:?}"
            );
            assert!(
                !value.trim().is_empty(),
                "{key} is a phantom whitespace-only field"
            );
        }
        // The nested list is a container, never a field of the unit, and its
        // children belong to it rather than to the row above.
        assert!(!rows[0].contains_key("REPORTINGUQCDETAILS.LIST"));
        assert!(!rows[0].contains_key("APPLICABLEFROM"));
        assert!(!rows[0].contains_key("REPORTINGUQCNAME"));
    }

    #[test]
    fn an_indented_inventory_response_parses_exactly_like_a_compact_one() {
        // The acceptance condition on bridge#379: both shapes are real, and
        // they must agree field for field.
        let indented = parse_lab_inventory_vouchers(&synthetic_inventory_vouchers(2, INDENT))
            .expect("indented response parses");
        let compact = parse_lab_inventory_vouchers(&synthetic_inventory_vouchers(2, ""))
            .expect("compact response parses");
        assert_eq!(indented, compact);
    }

    #[test]
    fn indented_inventory_fields_equal_the_fixture_values_exactly() {
        let rows = parse_lab_inventory_vouchers(&synthetic_inventory_vouchers(1, INDENT)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["date"], "20260401");
        assert_eq!(rows[0]["voucher_number"], "1");
        assert_eq!(rows[0]["party"], json!(party_name("Fixture Supplies & Co")));

        let entries = rows[0]["inventory_entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry["stock_item"], json!(party_name("Sodium Bicarbonate")));
        assert_eq!(entry["rate"], "80.00/Kgs");
        assert_eq!(entry["amount"], "-8000.00");
        // The leading space is Tally's own and must survive intact; only
        // the indentation that followed the value was ever spurious.
        assert_eq!(entry["actual_qty"], " 100.000 Kgs");
        assert_eq!(entry["billed_qty"], " 100.000 Kgs");
        // The reported symptom, verbatim: this came back "Main Location\r\n      ".
        assert_eq!(entry["godown"], json!(party_name("Main Location")));

        let batches = entry["batch_allocations"].as_array().unwrap();
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0]["batch"], "Batch-01");
        assert_eq!(batches[0]["godown"], json!(party_name("Main Location")));
        assert_eq!(batches[0]["actual_qty"], " 60.000 Kgs");
        assert_eq!(batches[0]["amount"], "-4800.00");
        assert_eq!(batches[1]["batch"], "Batch-02");
        assert_eq!(batches[1]["godown"], json!(party_name("Second Location")));
        assert_eq!(batches[1]["billed_qty"], " 40.000 Kgs");

        // Nothing anywhere in the tree carries a whitespace tail.
        assert_no_accumulation(&rows[0]);
    }

    /// Walks every string in the parsed tree and fails on the accumulation
    /// signature: a line break inside a value, or a trailing whitespace run.
    ///
    /// Deliberately not a blanket `trim` check. Tally left-pads a quantity
    /// with one real space, holding the sign position: every `ACTUALQTY` and
    /// `BILLEDQTY` across the captured inventory days carries it. Trimming
    /// values in the parser would corrupt correct output while appearing to fix
    /// bridge#379, so the fixtures below carry that shape and assert it exactly.
    fn assert_no_accumulation(value: &Value) {
        match value {
            Value::String(text) => {
                assert!(
                    !text.contains('\r') && !text.contains('\n'),
                    "value carries a line break: {text:?}"
                );
                assert_eq!(
                    text.trim_end(),
                    text,
                    "value carries a trailing indentation run: {text:?}"
                );
            }
            Value::Array(items) => items.iter().for_each(assert_no_accumulation),
            Value::Object(fields) => fields.values().for_each(assert_no_accumulation),
            _ => {}
        }
    }

    #[test]
    fn parsed_size_scales_with_voucher_count_rather_than_with_indentation() {
        // The accumulation inflated a parsed window in proportion to how many
        // elements followed each field, which is what pushed a full month past
        // `agent_response_too_large`. The control is that the same vouchers,
        // sent indented and compact, parse to the same number of bytes: on the
        // pre-fix parser the indented form was the wider of the two.
        let width = |count: usize, separator: &str| {
            parse_lab_inventory_vouchers(&synthetic_inventory_vouchers(count, separator))
                .unwrap()
                .iter()
                .map(|row| serde_json::to_string(row).unwrap().len())
                .sum::<usize>()
        };
        for count in [1, 4] {
            assert_eq!(
                width(count, INDENT),
                width(count, ""),
                "{count} indented vouchers parse wider than the same compact ones"
            );
        }
        // And what is left grows with the voucher count alone. GUIDs and dates
        // differ by a character or two between vouchers, so allow a small
        // constant rather than demanding an exact multiple.
        assert!(
            width(4, INDENT).abs_diff(width(1, INDENT) * 4) < 16,
            "parsed width {} is not four times {}",
            width(4, INDENT),
            width(1, INDENT)
        );
    }

    #[test]
    fn nested_accounting_allocations_stay_out_of_the_batch_and_the_entry() {
        let rows = parse_lab_inventory_vouchers(&synthetic_inventory_vouchers(1, INDENT)).unwrap();
        let entries = rows[0]["inventory_entries"].as_array().unwrap();
        let batches = entries[0]["batch_allocations"].as_array().unwrap();
        // The accounting allocation under Batch-01 also carries an AMOUNT.
        // It must not overwrite or extend the batch's own, nor the entry's.
        assert_eq!(batches[0]["amount"], "-4800.00");
        assert_eq!(entries[0]["amount"], "-8000.00");
    }

    #[test]
    fn a_scalar_split_across_cdata_rejoins_in_both_parsers() {
        // The production parser pins this shape in
        // `scalar_content_preserves_cdata_and_rejects_nested_markup`: a value
        // carried in or split by a CDATA section must read identically to the
        // same value as plain text. `Event::CData` is its own event, so a
        // parser without an arm for it drops the fragment silently -- and for
        // an AMOUNT that yields a wrong number that still looks like one.
        let voucher = |amount: &str| {
            format!(
                "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<VOUCHER><DATE>20260401</DATE><VOUCHERNUMBER>1</VOUCHERNUMBER>\
<VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><GUID>fixture-guid-1</GUID>\
<ISCANCELLED>No</ISCANCELLED>\
<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Sodium Bicarbonate</STOCKITEMNAME>\
<AMOUNT>{amount}</AMOUNT></ALLINVENTORYENTRIES.LIST>\
</VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
            )
        };
        let plain = parse_lab_inventory_vouchers(&voucher("-101.01")).unwrap();
        for split in [
            "-101<![CDATA[.]]>01",
            "<![CDATA[-101.01]]>",
            "-101<![CDATA[.01]]>",
        ] {
            let got = parse_lab_inventory_vouchers(&voucher(split)).unwrap();
            assert_eq!(got, plain, "inventory parser lost the CDATA in {split:?}");
        }

        // The same for a master row's scalar.
        let unit = |places: &str| {
            format!(
                "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<UNIT NAME=\"Kgs\"><NAME>Kgs</NAME><DECIMALPLACES>{places}</DECIMALPLACES></UNIT>\
</COLLECTION></DATA></BODY></ENVELOPE>"
            )
        };
        let plain = parse_lab_master_rows(&unit("3"), "Unit").unwrap();
        for split in ["<![CDATA[3]]>", "<![CDATA[]]>3"] {
            let got = parse_lab_master_rows(&unit(split), "Unit").unwrap();
            assert_eq!(got, plain, "master parser lost the CDATA in {split:?}");
        }
    }

    fn book_start(yyyymmdd: &str) -> NativeLedgerExportPeriod {
        let date = bridge_tally_core::TallyDate::parse(yyyymmdd.to_string()).unwrap();
        NativeLedgerExportPeriod::new(DateBoundaryProfile::ModeAgnostic, date.clone(), date)
            .unwrap()
    }

    #[test]
    fn render_lab_master_collection_carries_the_exact_company_name() {
        let request = render_lab_master_collection(
            "BRIDGE CORPUS GST",
            LabMasterKind::StockItem,
            &book_start("20240401"),
        )
        .unwrap();
        assert!(request.contains("<SVCURRENTCOMPANY>BRIDGE CORPUS GST</SVCURRENTCOMPANY>"));
        assert!(request.contains("<TYPE>StockItem</TYPE>"));
    }

    /// Drives [`lab_dated_master_read`] against the protocol simulator with a
    /// captured licensed company list: the live probe, the identity brackets,
    /// the paired read and the closing probe, in the order the runtime sends
    /// them. The read's request hash proves the dispatched request is the one
    /// rendered for the identity's own book start.
    async fn drive_dated_read(
        company_xml: String,
        closing_company_xml: String,
    ) -> (Result<(String, Evidence), ToolFailure>, Vec<String>, String) {
        use tally_protocol_simulator::{
            Fixture, ProductStatus, ResponseFraming, ScenarioPlan, WireEncoding,
        };
        let companies =
            bridge_tally_protocol::parse_companies_from_collection(&company_xml).unwrap();
        let observed = companies
            .iter()
            .find(|row| row.guid.as_deref() == Some("61c6de69-1748-461c-ad3f-162cb949df9f"))
            .unwrap();
        let identity = VerifiedCompanyIdentity::from_observed_companies(
            observed.name.clone(),
            crate::tally::test_company_guid(&observed.guid.clone().unwrap()),
            observed.company_number.clone().unwrap(),
            observed.books_from.clone().unwrap(),
            &companies,
        )
        .unwrap();
        let xml = |text: String| {
            ScenarioPlan::new(Fixture::SyntheticXml(text))
                .with_encoding(WireEncoding::Utf16Le)
                .with_framing(ResponseFraming::ContentLength)
        };
        let status = ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime));
        let items = xml(synthetic_stock_item_collection());
        let simulator = tally_protocol_simulator::SequenceSimulator::spawn(vec![
            status.clone(),
            xml(company_xml.clone()),
            xml(company_xml.clone()),
            items.clone(),
            status.clone(),
            items,
            status.clone(),
            xml(company_xml),
            status,
            xml(closing_company_xml),
        ])
        .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = Server::new(Settings {
            endpoint: TallyEndpointConfig {
                host: simulator.address().ip().to_string(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().to_path_buf(),
            max_rows: 500,
            max_bytes: 200_000,
            redaction: Redaction::None,
            import_enabled: false,
            posting: Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        let expected = render_lab_master_collection(
            identity.display_name(),
            LabMasterKind::StockItem,
            &book_start(identity.books_from_yyyymmdd()),
        )
        .unwrap();
        let result = lab_dated_master_read(&server, &identity, "test.dated", |period| {
            lab_master_collection_read(identity.display_name(), LabMasterKind::StockItem, period)
        })
        .await;
        let hashes = simulator
            .finish()
            .map(|observed| {
                observed
                    .into_iter()
                    .map(|request| request.request_body_sha256)
                    .collect()
            })
            .unwrap_or_default();
        let expected_sha256 = sha256_hex(&bridge_tally_protocol::encode_tally_xml_request_utf16le(
            &expected,
        ));
        (result, hashes, expected_sha256)
    }

    fn captured_licensed_companies() -> String {
        let bytes = include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-release-companies.utf16le.xml"
        );
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    }

    fn as_education(text: &str) -> String {
        text.replace(
            "<EDUMODE TYPE=\"Logical\">No</EDUMODE>",
            "<EDUMODE TYPE=\"Logical\">Yes</EDUMODE>",
        )
    }

    #[tokio::test]
    async fn a_dated_master_read_sends_the_identitys_book_start_to_tally() {
        let company = captured_licensed_companies();
        let (result, hashes, expected) = drive_dated_read(company.clone(), company).await;
        let (xml, _) = result.unwrap();
        assert!(xml.contains("Sodium Bicarbonate"));
        assert!(
            hashes.iter().filter(|hash| **hash == expected).count() == 2,
            "the paired read is the request rendered for BOOKSFROM: {hashes:?} vs {expected}"
        );
    }

    #[tokio::test]
    async fn a_mode_change_during_a_dated_master_read_refuses_it() {
        let company = captured_licensed_companies();
        let (result, _, _) = drive_dated_read(company.clone(), as_education(&company)).await;
        assert_eq!(
            result.unwrap_err().code,
            "lab_master_period_boundary_changed"
        );
    }

    #[test]
    fn the_book_start_is_admitted_by_the_observed_boundary_profile() {
        let licensed = book_start_period(DateBoundaryProfile::ModeAgnostic, "20240415").unwrap();
        assert_eq!(licensed.from().as_str(), "20240415");
        assert_eq!(licensed.to().as_str(), "20240415");
        // Education accepts only day 01, 02 or 31 as a boundary; a book start
        // it would not honour is refused rather than sent and widened.
        let education = DateBoundaryProfile::EducationRestricted;
        assert_eq!(
            book_start_period(education, "20240415").unwrap_err(),
            "lab_master_period_unsupported"
        );
        assert_eq!(
            book_start_period(education, "20240401")
                .unwrap()
                .from()
                .as_str(),
            "20240401"
        );
        assert_eq!(
            book_start_period(education, "2024-04-01").unwrap_err(),
            "lab_master_period_invalid"
        );
    }

    #[test]
    fn every_lab_master_read_loads_the_book_start_period() {
        // bridge#568: an undated master read reports the loaded display
        // period's opening, not the book's.
        for kind in LabMasterKind::ALL {
            let request =
                render_lab_master_collection("BRIDGE CORPUS GST", kind, &book_start("20240401"))
                    .unwrap();
            let statics = request
                .split_once("<STATICVARIABLES>")
                .and_then(|(_, rest)| rest.split_once("</STATICVARIABLES>"))
                .map(|(inner, _)| inner)
                .unwrap();
            assert_eq!(
                statics,
                "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>\
<SVCURRENTCOMPANY>BRIDGE CORPUS GST</SVCURRENTCOMPANY>\
<SVFROMDATE TYPE=\"Date\">20240401</SVFROMDATE>\
<SVTODATE TYPE=\"Date\">20240401</SVTODATE>",
                "{}",
                kind.tally_type()
            );
        }
    }

    /// #1904: the candidate narrow read is the agent's class-resolved read with only its entry
    /// wildcard narrowed, so a difference between the two answers is the FETCH list's alone.
    #[test]
    fn the_narrow_purchase_identity_read_differs_from_the_agent_read_only_in_its_entry_fields() {
        let from = bridge_tally_core::TallyDate::parse("20251201").unwrap();
        let to = bridge_tally_core::TallyDate::parse("20251231").unwrap();
        let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(
            "BRIDGE GST LEDGER LAB",
            "00000000-0000-4000-8000-000000000002",
        );
        let company = identity.company_name();
        let narrow = render_agent_lab_purchase_identity_vouchers(company, &from, &to);
        let agent = render_agent_class_vouchers_in_span(company, &from, &to, None);
        let entries = "ALLLEDGERENTRIES.LEDGERNAME,ALLLEDGERENTRIES.AMOUNT,\
ALLLEDGERENTRIES.ISDEEMEDPOSITIVE,ALLLEDGERENTRIES.BILLALLOCATIONS.*,";
        assert_eq!(narrow.matches(entries).count(), 1, "{narrow}");
        assert_eq!(narrow.replace(entries, "ALLLEDGERENTRIES.*,"), agent);
    }

    #[test]
    fn purchase_identity_differences_name_the_voucher_and_field_never_their_values() {
        let row = |guid: &str, party: &str| {
            json!({"guid": guid, "party": party, "reference": "GS1/P/0001",
                   "amounts": [{"ledger": "Purchase - Goods", "amount": "-10000.00"}]})
        };
        let agent = vec![
            row("g-1", "SYN GS1 Supplier B"),
            row("g-2", "SYN GS1 Supplier B"),
        ];
        assert!(purchase_identity_differences(&agent, &agent.clone()).is_empty());
        // A bill allocation the narrow read lost, a voucher only one read has.
        let mut narrow = vec![agent[0].clone()];
        narrow[0]["amounts"][0]["bill_allocations"] = json!([]);
        let found = purchase_identity_differences(&agent, &narrow);
        assert_eq!(
            found,
            vec![
                json!({"guid": "g-1", "field": "amounts"}),
                json!({"guid": "g-2", "only_in": "agent"}),
            ]
        );
        assert!(!found
            .iter()
            .any(|item| item.to_string().contains("SYN GS1")));
    }

    /// An entry's opt-in details on the agent read are not a difference: the narrow read never
    /// asks for them (#2027).
    #[test]
    fn purchase_identity_differences_ignore_opt_in_entry_details() {
        let row = |guid: &str| json!({"guid": guid, "amounts": [{"ledger": "Purchase - Goods", "amount": "-10000.00"}]});
        let narrow = vec![row("g-1")];
        let mut agent = narrow.clone();
        for (key, value) in [
            ("gst_details", json!({"rates": []})),
            (
                "gst_details_unreadable",
                json!("gst_details_rates_too_many"),
            ),
            ("bank_allocations", json!([])),
            ("goods_lines", json!([])),
        ] {
            agent[0]["amounts"][0][key] = value;
        }
        assert!(purchase_identity_differences(&agent, &narrow).is_empty());
        agent[0]["amounts"][0]["amount"] = json!("-9000.00");
        assert_eq!(
            purchase_identity_differences(&agent, &narrow),
            vec![json!({"guid": "g-1", "field": "amounts"})]
        );
    }

    #[test]
    fn the_identity_read_takes_a_window_of_at_most_31_days() {
        let date = |text: &str| bridge_tally_core::TallyDate::parse(text).unwrap();
        assert!(identity_window_fits(&date("20251201"), &date("20251201")));
        assert!(identity_window_fits(&date("20251201"), &date("20251231")));
        assert!(!identity_window_fits(&date("20251201"), &date("20260101")));
        assert!(identity_window_fits(&date("20250201"), &date("20250303")));
        assert!(!identity_window_fits(&date("20250401"), &date("20260331")));
    }

    /// A native post's REMOTEID and a voucher GUID, from the merge gate's
    /// synthetic-UUID registry (the second is BRIDGE SHAPE LAB's company GUID
    /// with a MasterID).
    const PROBE_REMOTE_ID: &str = "00000000-0000-4000-8000-000000000002";
    const PROBE_GUID: &str = "3a6bd6e1-b835-4bff-89dd-8a6af138c346-000000ce";

    fn probe_day() -> bridge_tally_core::TallyDate {
        bridge_tally_core::TallyDate::parse("20250410".to_string()).unwrap()
    }

    #[test]
    fn a_probe_key_is_a_lowercase_uuid_or_a_voucher_guid() {
        for key in [PROBE_REMOTE_ID, PROBE_GUID] {
            assert_eq!(ProbeKey::new(key).unwrap().as_str(), key);
        }
        for key in [
            "",
            "00000000-0000-4000-8000-00000000000",
            "00000000-0000-4000-8000-0000000000022",
            "00000000-0000-4000-8000-00000000000A",
            "00000000-0000-4000-8000-00000000000\"",
            "00000000-0000-4000-8000-000000000002 ",
            "00000000000040008000000000000002",
            "3a6bd6e1-b835-4bff-89dd-8a6af138c346-000000c",
            "3a6bd6e1-b835-4bff-89dd-8a6af138c346-000000ce-00000001",
            "3a6bd6e1-b835-4bff-89dd-8a6af138c346-000000cg",
        ] {
            assert_eq!(
                ProbeKey::new(key),
                Err("lab_probe_key_invalid".to_string()),
                "{key:?}"
            );
        }
        assert_eq!(
            ProbeTerm::parse("REMOTEID"),
            Err("lab_probe_term_invalid".to_string())
        );
    }

    #[test]
    fn the_key_probe_request_has_the_term_and_key_as_its_only_variables() {
        let key = ProbeKey::new(PROBE_REMOTE_ID).unwrap();
        let request = |term| {
            render_lab_voucher_key_probe("BRIDGE UPSERT LAB", &probe_day(), term, &key).unwrap()
        };
        assert_eq!(
            request(ProbeTerm::RemoteId),
            r#"<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Lab Voucher Key Probe</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE UPSERT LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250410</SVFROMDATE><SVTODATE TYPE="Date">20250410</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeLabKeyProbe">$Date &gt;= $$Date:"20250410" AND $Date &lt;= $$Date:"20250410" AND $RemoteID = "00000000-0000-4000-8000-000000000002"</SYSTEM><COLLECTION NAME="Bridge Lab Voucher Key Probe" ISMODIFY="No"><TYPE>Voucher</TYPE><FETCH>DATE,VOUCHERTYPENAME,GUID,MASTERID,ALTERID,ISCANCELLED,ISOPTIONAL</FETCH><COMPUTE>BRIDGEREMOTEID:$RemoteID</COMPUTE><FILTERS>BridgeLabKeyProbe</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"#
        );
        assert_eq!(
            request(ProbeTerm::Guid),
            request(ProbeTerm::RemoteId).replace(r#"AND $RemoteID = ""#, r#"AND $GUID = ""#)
        );
        for term in [ProbeTerm::Guid, ProbeTerm::RemoteId] {
            assert!(
                crate::tally::agent_read_request::AgentReadRequest::parse(request(term)).is_ok()
            );
        }
    }

    #[test]
    fn a_probe_answer_counts_only_rows_with_a_guid_and_says_what_remote_id_holds() {
        let answer = |remote_id: &str| {
            format!(
                "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<VOUCHER REMOTEID=\"{PROBE_GUID}\" VCHTYPE=\"Payment\"><DATE>20250410</DATE>\
<VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>{PROBE_GUID}</GUID><MASTERID>206</MASTERID>\
<ALTERID>41</ALTERID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
<BRIDGEREMOTEID>{remote_id}</BRIDGEREMOTEID></VOUCHER>\
<VOUCHER>\r\n</VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
            )
        };
        let key = ProbeKey::new(PROBE_REMOTE_ID).unwrap();
        let read = |xml: &str| {
            let rows = parse_lab_master_rows(xml, "VOUCHER").unwrap();
            key_probe_result(ProbeTerm::RemoteId, &key, &probe_day(), &rows)
        };
        // $RemoteID holds the voucher's own GUID: the key is not there
        let guid = read(&answer(PROBE_GUID));
        assert_eq!(guid["vouchers_with_guid"], 1);
        assert_eq!(
            guid["rows_without_guid"], 1,
            "the empty row is not a voucher"
        );
        assert_eq!(guid["vouchers"][0]["guid"], PROBE_GUID);
        assert_eq!(guid["vouchers"][0]["master_id"], "206");
        assert_eq!(guid["vouchers"][0]["remote_id_equals_guid"], true);
        assert_eq!(guid["vouchers"][0]["remote_id_equals_key"], false);
        // $RemoteID holds the key a native post sent
        let sent = read(&answer(PROBE_REMOTE_ID));
        assert_eq!(sent["vouchers"][0]["remote_id_equals_key"], true);
        assert_eq!(sent["vouchers"][0]["remote_id_equals_guid"], false);
        // only an empty row: no voucher, whatever the filter asked
        let empty = read(
            "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<VOUCHER></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>",
        );
        assert_eq!(empty["vouchers_with_guid"], 0);
        assert_eq!(empty["rows_without_guid"], 1);
        assert_eq!(empty["vouchers"], json!([]));
        assert_eq!(empty["term"], "remote_id");
        assert_eq!(empty["key"], PROBE_REMOTE_ID);
        assert_eq!(empty["date"], "20250410");
    }

    #[test]
    fn the_key_probe_reads_only_the_lab_target_company() {
        let config = LabGuardConfig::from_values(TARGET_GUID, "").unwrap();
        assert_eq!(probe_target_admitted(&config, TARGET_GUID), Ok(()));
        assert_eq!(
            probe_target_admitted(&config, &TARGET_GUID.to_ascii_uppercase()),
            Ok(())
        );
        assert_eq!(
            probe_target_admitted(&config, DENY_GUID_1),
            Err("lab_probe_company_not_target".to_string())
        );
    }
}
