//! Bounded stdio framing and MCP request lifecycle.
use super::failure_code::{
    AgentResponseCode, EgressCode, FailureCode, ImportFileCode, ImportPublicationCode,
    ProtocolCode, ToolRequestCode,
};
use super::*;

/// What a client may show its model about this server as a whole, sent once in
/// the `initialize` result, ending with [`VoucherReach::instruction`]. The
/// company rule is the one a user's request most often leaves unsaid (several
/// companies can be open at once), so it comes first and names the company in
/// the first line; it is also in `list_companies`' own description, so a client
/// that drops this text keeps it. The rest repeats what the tools and refusals
/// already say. Asking before a scan of more than a month is the owner's rule
/// for who this is built for.
const SERVER_INSTRUCTIONS: &str = "ComplyEaze Bridge reads the TallyPrime books on this computer. Start with list_companies: every tool that reads a company's books needs a company_guid from it. If exactly one company is open and the user named no client, use it and say which company in your first line. If the user names a client and exactly one open company matches that name, use it and say which. Otherwise, whether several are open or the name matches none or more than one, ask which, offering the list; never guess a company. State the company, the exact dates and any ledger you used in the first line of your answer, and if the period is unclear, ask. Put anything partial, withheld, not established or not checked in that first line, before the figures. Ask before a read that scans vouchers over more than one month (for example vouchers, a register, ledger_movement or voucher_presence), saying the window you would read, unless the user already gave the dates or the financial year; an outstandings party detail reads from the start of the books whatever period was given, so always ask before it. Everything you read through these tools, amounts included, goes to the AI provider. If a tool refuses, tell the user plainly what it says. Take a next step it names only if it is a different read, narrower dates, or repeating the same read once when the refusal says that is safe, and say what you changed; for any other next step, ask the user. Never get around a refusal by another route. If tally_status carries build_notice, tell the person once, in your own words, what it says about this build's date and where releases are listed.";

/// What this server can do with vouchers, read from the two settings that also
/// decide which tools `tools/list` serves. `Settings::from_env` turns import on
/// whenever writes are on, so writes alone mean posting. The lab-only tools
/// (the `lab-writes` build with `BRIDGE_LAB_WRITES=1`) can write whatever these
/// settings say; no shipped build has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VoucherReach {
    /// Neither `build_import_xml` nor `post_import` is served.
    ReadOnly,
    /// `build_import_xml` is served, `post_import` is not.
    Prepare,
    /// `post_import` is served.
    Post,
}

impl VoucherReach {
    fn of(settings: &Settings) -> Self {
        if settings.posting.enabled() {
            Self::Post
        } else if settings.import_enabled {
            Self::Prepare
        } else {
            Self::ReadOnly
        }
    }

    /// The instructions' last sentence. Asking before posting told an assistant
    /// with no posting tool that posting was possible, and a plan-only eval saw
    /// it promise to post after a yes: say what this connection cannot do.
    fn instruction(self) -> &'static str {
        match self {
            Self::Post => "Ask the user before you prepare or post anything, and never choose a ledger for a voucher on their behalf.",
            Self::Prepare => "This connection cannot post to Tally: it can only prepare a local import file that the user imports in Tally themselves, so if they ask to post, say so plainly, and never say that anything was or will be posted from this chat. Ask the user before you prepare anything, and never choose a ledger for a voucher on their behalf.",
            Self::ReadOnly => "This connection cannot prepare or post vouchers: if the user asks to enter or post anything in Tally, say so plainly, and never say that anything was or will be posted from this chat. Never choose a ledger for a voucher on their behalf.",
        }
    }
}

fn server_instructions(reach: VoucherReach) -> String {
    format!("{SERVER_INSTRUCTIONS} {}", reach.instruction())
}

pub(super) async fn serve_stdio<R, W>(
    server: Server,
    mut reader: R,
    stdout: &mut W,
) -> Result<(), FailureCode>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut initialized = false;
    let mut framer = Framer::default();
    let mut pending = std::collections::VecDeque::new();
    loop {
        let frame = match pending.pop_front() {
            Some(frame) => frame,
            None => match framer.read(&mut reader, MAX_REQUEST_BYTES).await? {
                Some(frame) => frame,
                None => break,
            },
        };
        let request = match frame.and_then(parse_request) {
            Ok(request) => request,
            Err((code, message)) => {
                write_response(
                    stdout,
                    &json!({"jsonrpc":"2.0","id":null,"error":{"code":code,"message":message}}),
                    server.settings.max_bytes,
                )
                .await?;
                continue;
            }
        };
        let id = request.get("id").cloned();
        let method = request["method"].as_str().expect("validated method");
        let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
        // Reserve the largest recovery envelope before a tool can persist a
        // batch. Batch IDs are generated locally as bridge-<UUID> (42 bytes).
        if id
            .as_ref()
            .is_some_and(|id| !request_id_fits_response_cap(id, server.settings.max_bytes))
        {
            write_response(stdout, &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":ProtocolCode::RequestIdTooLarge.as_str()}}), server.settings.max_bytes).await?;
            continue;
        }
        if id.is_none() && method == "tools/call" {
            let tool = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            server.append_notification_refusal_egress(tool, &arguments)?;
            continue;
        }
        let mut egress = None;
        let mut recovery_batch_id = None;
        let mut input_failed = None;
        let result = match method {
            "initialize" if initialized => Err(ProtocolCode::AlreadyInitialized.into()),
            "initialize" if id.is_none() => continue,
            "initialize" => params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .ok_or(ProtocolCode::InitializeProtocolVersionRequired.into())
                .and_then(negotiate_protocol)
                .map(|protocol_version| {
                    initialized = true;
                    let mut result = json!({"protocolVersion": protocol_version, "capabilities": {"tools": {}}, "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION}});
                    // Guidance is never traded for the handshake: at a cap
                    // too small to carry it, or beside a request id so long
                    // that the reply would not fit, initialize still succeeds.
                    let id_bytes = id.as_ref().map_or(0, |id| id.to_string().len());
                    if server.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET
                        && id_bytes <= 256
                    {
                        result["instructions"] =
                            json!(server_instructions(VoucherReach::of(&server.settings)));
                    }
                    result
                }),
            "notifications/initialized" => {
                if id.is_none() {
                    continue;
                }
                Ok(json!({}))
            }
            "ping" => Ok(json!({})),
            _ if !initialized => Err(ProtocolCode::InitializeRequired.into()),
            "tools/list" => Ok(json!({"tools": catalog::listed_tool_definitions(server.settings.import_enabled, server.settings.posting.enabled(), server.settings.audit_enabled, server.settings.master_writes_enabled)})),
            "tools/call" => match params.get("name").and_then(Value::as_str) {
                Some(name) => {
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if catalog::registered_tool_definitions(true, true).as_array().is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name)) {
                    let response = if let Some(tool) = PostTool::of(name) {
                        match run_named_post(
                            &server,
                            name,
                            id.as_ref().expect("tool requests have IDs"),
                            &arguments,
                            &mut reader, &mut framer, &mut pending,
                            stdout,
                        ).await? {
                            ToolCallEnd::Answered(tool_response) => *tool_response,
                            ToolCallEnd::Withdrawn { request_trail } => {
                                let mut cancelled = server.finish_tool_response(name, &arguments, Utc::now(),
                                    server.cancelled_post_for_response(tool, &arguments));
                                cancelled.egress.request_trail = request_trail;
                                cancelled
                            }
                        }
                    } else {
                        let cancellation = tokio_util::sync::CancellationToken::new();
                        let outcome = await_read(
                            crate::tally::runtime::TOOL_CANCELLATION.scope(
                                cancellation.clone(),
                                // One wire-lock wait budget for the whole call (#697).
                                crate::tally::runtime::with_operation_wire_budget(
                                    server.call_tool_response(name, arguments.clone()),
                                ),
                            ),
                            InFlightRead {
                                id: id.as_ref().expect("tool requests have IDs"),
                                cancellation: &cancellation,
                                cancellable: !name.starts_with("lab_import_"),
                            },
                            &server,
                            &mut reader, &mut framer, &mut pending,
                            stdout,
                        )
                        .await;
                        input_failed = outcome.input_failed;
                        outcome.response
                    };
                    recovery_batch_id = response.recovery_batch_id;
                    egress = Some(response.egress);
                    Ok(response.value)
                } else {
                    egress = Some(EgressContext {
                        evidence: None,
                        tool: name.to_string(),
                        args_sha256: sha256_json(&arguments),
                        company_guid: None,
                        request_trail: None,
                    });
                    Err(AgentToolCode::ToolNotFound.into())
                }
                }
                None => Err(ProtocolCode::ToolNameRequired.into()),
            },
            _ => Err(ProtocolCode::MethodNotFound.into()),
        };
        if let Some(id) = id {
            finish_response(
                &server,
                stdout,
                id,
                result,
                egress,
                recovery_batch_id,
                method == "tools/call",
            )
            .await?;
        }
        if let Some(error) = input_failed {
            return Err(error);
        }
    }
    Ok(())
}

/// The ceiling on one control message: the answer to initialize, ping or
/// tools/list, or the refusal of an unknown method. Its content is fixed by the
/// build and the request id (which `max_bytes` already bounds), never book
/// data, so it is held to this rather than to `max_bytes`, which bounds what a
/// tool returns from the books. A tool list larger than a user's `max_bytes`
/// would otherwise leave the server answering without any tools.
pub(super) const CONTROL_RESPONSE_MAX_BYTES: usize = 1_000_000;

// The same final framing path handles success, cap replacements and durable
// batch recovery after receipt failure. Tests exercise this with persisted builds.
pub(super) async fn finish_response<W: AsyncWrite + Unpin>(
    server: &Server,
    stdout: &mut W,
    id: Value,
    result: Result<Value, FailureCode>,
    mut egress: Option<EgressContext>,
    recovery_batch_id: Option<String>,
    is_tool: bool,
) -> Result<(), FailureCode> {
    let mut pending_evidence = egress.as_mut().and_then(|context| context.evidence.take());
    let outcome: Result<(), FailureCode> = async {
        let mut response = match result {
            Ok(result) => json!({"jsonrpc":"2.0","id":id.clone(),"result":result}),
            Err(code) => {
                let error_code = if code == ToolRequestCode::RequestCancelled.into() {
                    -32800
                } else if code == ProtocolCode::MethodNotFound.into() {
                    -32601
                } else {
                    -32602
                };
                json!({"jsonrpc":"2.0","id":id.clone(),"error":{"code":error_code,"message":code.as_str()}})
            }
        };
        // A reconciliation result is an intentional, structured tool payload:
        // callers need its saved batch ID, counters, readback state and evidence.
        // Only replace cap-stage errors, whose structured content has no result.
        if recovery_batch_id.is_some()
            && response["result"]["isError"] == true
            && response["result"]["structuredContent"]["result"]["error"].is_null()
        {
            let code = response["result"]["structuredContent"]["result"]["error"]["code"]
                .as_str()
                .or_else(|| response["result"]["structuredContent"]["error"]["code"].as_str())
                .unwrap_or(ImportPublicationCode::BuildRecoveryRequired.as_str());
            response = recovery_error(id.clone(), recovery_batch_id.as_deref(), code);
        }
        // Tools may reduce an explicitly paged result. Control messages (including
        // the tool catalogue) must either fit intact under their own ceiling or
        // return a bounded refusal.
        let recovery_code = recovery_batch_id.as_ref().and_then(|_| {
            response["result"]["structuredContent"]["result"]["error"]["code"]
                .as_str()
                .map(str::to_string)
        });
        let frame_cap = if is_tool {
            server.settings.max_bytes
        } else {
            server.settings.max_bytes.max(CONTROL_RESPONSE_MAX_BYTES)
        };
        let fits = if is_tool {
            enforce_jsonrpc_response_byte_cap(&mut response, frame_cap).is_ok()
        } else {
            response.to_string().len() < frame_cap
        };
        if !fits {
            response = recovery_error(
                id.clone(),
                recovery_batch_id.as_deref(),
                recovery_code
                    .as_deref()
                    .unwrap_or(AgentResponseCode::TooLarge.as_str()),
            );
        }
        let mut serialized_response = serialize_response(&response, frame_cap)?;
        let mut terminal_egress_error = None;
        let mut prepared_receipt = None;
        if let Some(egress) = egress {
            match server.append_framed_egress(egress, &response, &serialized_response) {
                Ok(receipt) => prepared_receipt = Some(receipt),
                Err(error) => {
                    if let Some(evidence) = pending_evidence.as_mut() {
                        evidence.state = "partial";
                        evidence.reason_code = Some(error.as_str().to_string());
                    }
                    if matches!(
                        error,
                        EgressCode::RecordRollbackFailed | EgressCode::LogIncomplete
                    ) {
                        terminal_egress_error = Some(error);
                    }
                    if recovery_batch_id.is_some() {
                        response = recovery_error_with_dispatch(
                            id,
                            recovery_batch_id.as_deref(),
                            error.as_str(),
                            &response,
                            server.settings.max_bytes,
                        );
                    } else if !attach_build_egress_failure(&mut response) {
                        return Err(error.into());
                    }
                    enforce_jsonrpc_response_byte_cap(&mut response, server.settings.max_bytes)?;
                    serialized_response = serialize_response(&response, server.settings.max_bytes)?;
                }
            }
        }
        if let Some(mut evidence) = pending_evidence.take() {
            if let Some(code) = response["error"]["message"].as_str() {
                evidence.state = "partial";
                evidence.reason_code = Some(code.to_string());
            }
            server.record_evidence(evidence);
        }
        stdout
            .write_all(serialized_response.as_bytes())
            .await
            .map_err(|_| ProtocolCode::StdioWriteFailed)?;
        stdout
            .flush()
            .await
            .map_err(|_| ProtocolCode::StdioFlushFailed)?;
        if let Some(receipt) = prepared_receipt {
            // A missing completion is deliberately ambiguous: output may have been
            // partial, fully written, or consumed before recording failed. Stop on
            // append failure rather than dispatch another request without audit.
            server.append_stdio_write_completed(receipt)?;
        }
        match terminal_egress_error {
            Some(error) => Err(error.into()),
            None => Ok(()),
        }
    }
    .await;
    // Serialization or receipt failure can withhold the frame entirely. Keep
    // its completed source commitments, but do not leave a complete claim.
    if let Some(mut evidence) = pending_evidence {
        evidence.state = "partial";
        evidence.reason_code = outcome.as_ref().err().map(|code| code.as_str().to_string());
        server.record_evidence(evidence);
    }
    outcome
}

fn recovery_error(id: Value, batch_id: Option<&str>, message: &str) -> Value {
    let mut response = json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":message}});
    if let Some(batch_id) = batch_id {
        response["error"]["data"] = json!({"batch_id":batch_id});
    }
    response
}

fn recovery_error_with_dispatch(
    id: Value,
    batch_id: Option<&str>,
    message: &str,
    original: &Value,
    max_bytes: usize,
) -> Value {
    let fallback = recovery_error(id.clone(), batch_id, message);
    let mut response = fallback.clone();
    let result = &original["result"]["structuredContent"]["result"];
    let mut data = response["error"]["data"].take();
    if let Some(attempted) = result["attempt_recorded"].as_bool() {
        data["attempt_recorded"] = json!(attempted);
    }
    if let Some(dispatch) = compact_dispatch_response(&result["dispatch_response"]) {
        data["dispatch"] = json!({"state":"reconciliation_required","resent":false});
        data["dispatch_response"] = dispatch;
    }
    // A ledger create keeps Tally's counters in `counters`. This keeps them when
    // the egress record of the answer could not be written. It is not the cap
    // on the answer's size: an answer over the cap is withheld as
    // `agent_response_too_large` with the batch id alone, and its counters,
    // state and alert are dropped.
    if let Some(counters) = compact_master_counters(&result["counters"]) {
        data["counters"] = counters;
    }
    response["error"]["data"] = data;
    if response.to_string().len() < max_bytes {
        response
    } else {
        fallback
    }
}

pub(super) fn compact_dispatch_response(response: &Value) -> Option<Value> {
    let request_sha256 = response["request_sha256"].as_str()?;
    let response_sha256 = response["response_sha256"].as_str()?;
    if !is_sha256(request_sha256) || !is_sha256(response_sha256) {
        return None;
    }
    let bytes = response["bytes"].as_u64()?;
    let outcome = &response["outcome"];
    let outcome = compact_dispatch_outcome(outcome);
    Some(json!({
        "request_sha256":request_sha256,
        "response_sha256":response_sha256,
        "bytes":bytes,
        "outcome":outcome,
    }))
}

/// Tally's counters as a ledger create reports them: all seven, each a number.
/// Anything else (null included) is not kept.
fn compact_master_counters(counters: &Value) -> Option<Value> {
    let counters = counters.as_object()?;
    let counter = |name| counters.get(name).and_then(Value::as_u64);
    Some(json!({
        "created":counter("created")?,
        "altered":counter("altered")?,
        "deleted":counter("deleted")?,
        "ignored":counter("ignored")?,
        "errors":counter("errors")?,
        "cancelled":counter("cancelled")?,
        "exceptions":counter("exceptions")?
    }))
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn compact_dispatch_outcome(outcome: &Value) -> Option<Value> {
    let application_status = outcome["application_status"].as_str()?;
    if !matches!(application_status, "success" | "failure" | "not_reported") {
        return None;
    }
    let counters = outcome["counters"].as_object()?;
    let counter = |name| counters.get(name).and_then(Value::as_u64);
    let presence = counters.get("counter_presence")?.as_object()?;
    let reported = |name| presence.get(name).and_then(Value::as_bool);
    let mut compact = json!({
        "application_status":application_status,
        "counters":{
            "created":counter("created")?,
            "altered":counter("altered")?,
            "deleted":counter("deleted")?,
            "ignored":counter("ignored")?,
            "errors":counter("errors")?,
            "cancelled":counter("cancelled")?,
            "exceptions":counter("exceptions")?,
            "line_error_count":counter("line_error_count")?,
            "counter_presence":{
                "created":reported("created")?,
                "altered":reported("altered")?,
                "deleted":reported("deleted")?,
                "ignored":reported("ignored")?,
                "errors":reported("errors")?,
                "cancelled":reported("cancelled")?,
                "exceptions":reported("exceptions")?
            }
        },
        "exceptions_were_reported":outcome["exceptions_were_reported"].as_bool()?
    });
    // Kept when reported, as the journaled outcome keeps it; a value that is
    // not a number makes the outcome unusable rather than silently dropped.
    match outcome.get("last_vch_id") {
        None => {}
        Some(value) => compact["last_vch_id"] = json!(value.as_u64()?),
    }
    Some(compact)
}

fn request_id_fits_response_cap(id: &Value, max_bytes: usize) -> bool {
    recovery_error(
        id.clone(),
        Some("bridge-00000000-0000-0000-0000-000000000000"),
        ImportPublicationCode::BuildRecoveryRequired.as_str(),
    )
    .to_string()
    .len()
        < max_bytes
}

// Independently bounds caller-controlled memory; response caps cannot bound stdin.
const MAX_REQUEST_BYTES: usize = 5_000_000;
pub(in crate::agent) type Frame = Result<String, (i32, &'static str)>;

// State survives a cancelled read future when a write finishes between frame
// fragments. Dropping a local Vec here would corrupt the next MCP request.
#[derive(Default)]
pub(in crate::agent) struct Framer {
    bytes: Vec<u8>,
    oversized: bool,
}

impl Framer {
    async fn read<R: AsyncBufRead + Unpin>(
        &mut self,
        reader: &mut R,
        cap: usize,
    ) -> Result<Option<Frame>, FailureCode> {
        loop {
            let chunk = reader
                .fill_buf()
                .await
                .map_err(|_| ProtocolCode::StdioReadFailed)?;
            if chunk.is_empty() {
                let incomplete = !self.bytes.is_empty() || self.oversized;
                self.bytes.clear();
                self.oversized = false;
                return Ok(incomplete.then_some(Err((-32700, "Incomplete message"))));
            }
            let newline = chunk.iter().position(|byte| *byte == b'\n');
            let length = newline.map_or(chunk.len(), |index| index + 1);
            if !self.oversized && self.bytes.len().saturating_add(length) <= cap {
                self.bytes.extend_from_slice(&chunk[..length]);
            } else {
                self.oversized = true;
                self.bytes.clear();
            }
            reader.consume(length);
            if newline.is_some() {
                let oversized = std::mem::take(&mut self.oversized);
                let bytes = std::mem::take(&mut self.bytes);
                return Ok(Some(if oversized {
                    Err((-32600, ProtocolCode::RequestTooLarge.as_str()))
                } else {
                    String::from_utf8(bytes).map_err(|_| (-32700, "Parse error"))
                }));
            }
        }
    }
}

struct PostRequest<'a> {
    /// The tool being called: the voucher post or the master post, which keep
    /// their dispatch records in different journals.
    tool: &'a str,
    id: &'a Value,
    args: &'a Value,
    /// Withdraws the post before its next queued Tally operation (#554).
    cancellation: &'a tokio_util::sync::CancellationToken,
}

/// Withdraw a post that has written no intent (#725). Its approval is revoked,
/// which closes an open dialog and leaves nothing an intent could be written
/// under, and it stops before its next queued Tally operation. The operation in
/// flight, and one already admitted to the queue, run in full rather than being
/// abandoned: dropping one would leave Tally serving a request nobody reads
/// (protocol reference §11b.2). It is awaited with no cap. Each request is
/// bounded by the transport's deadline (20 seconds by default, configurable up
/// to 120), and an operation waits at most the queue deadline (30 seconds by
/// default) to start. The longest is the queue's lease operation, about 32
/// requests for a Journal and 38 for a bank voucher, so at the defaults a
/// cancelled post can hold this server for about 11 to 13 minutes at worst
/// (#778 would stop it between requests). Input is read meanwhile.
fn withdraw_post(server: &Server, request: &PostRequest<'_>) {
    request.cancellation.cancel();
    let tool = PostTool::of(request.tool);
    debug_assert!(tool.is_some(), "a post tool");
    if let (Some(batch_id), Some(tool)) =
        (request.args.get("batch_id").and_then(Value::as_str), tool)
    {
        server.post_approvals.revoke_of(
            tool.kind(),
            batch_id,
            ToolRequestCode::RequestCancelled.as_str(),
        );
    }
}

/// How a tool call in flight ended.
pub(in crate::agent) enum ToolCallEnd {
    /// The call's own response, sent as it is. Boxed: it is ten times the
    /// size of the other variant.
    Answered(Box<ToolResponse>),
    /// A post withdrawn before its intent (#725). The call is answered as
    /// cancelled, and that answer's receipt carries the trail of the sends
    /// that did run (#944).
    Withdrawn { request_trail: Option<Value> },
}

/// The tools that post to Tally behind a native approval, and so run through
/// [`run_named_post`] rather than as an ordinary call.
fn is_post_tool(name: &str) -> bool {
    PostTool::of(name).is_some()
}

/// A post tool, by the journal that records its sends: the one list of them,
/// which a cancellation reads to classify the post and revoke its approval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::agent) enum PostTool {
    Vouchers,
    Ledger,
    Stock,
}

impl PostTool {
    /// The post tool `name` names; `None` for any other tool.
    pub(in crate::agent) fn of(name: &str) -> Option<Self> {
        match name {
            "post_import" => Some(Self::Vouchers),
            "post_ledger_creates" => Some(Self::Ledger),
            "post_stock_item" => Some(Self::Stock),
            _ => None,
        }
    }

    /// The approval kind its post takes: a stock item is a master.
    fn kind(self) -> crate::tally::approved_import::PostKind {
        use crate::tally::approved_import::PostKind;
        match self {
            Self::Vouchers => PostKind::Vouchers,
            Self::Ledger | Self::Stock => PostKind::Masters,
        }
    }
}

/// Run one `post_import` call to its end while servicing input: the one path
/// every agent post takes. It runs under its own withdrawal token (#725): a
/// cancellation before its intent stops it before its next Tally operation,
/// never in one.
#[cfg(test)]
pub(in crate::agent) async fn run_post<R, W>(
    server: &Server,
    id: &Value,
    args: &Value,
    reader: &mut R,
    framer: &mut Framer,
    pending: &mut std::collections::VecDeque<Frame>,
    stdout: &mut W,
) -> Result<ToolCallEnd, FailureCode>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    run_named_post(
        server,
        "post_import",
        id,
        args,
        reader,
        framer,
        pending,
        stdout,
    )
    .await
}

/// [`run_post`] for `tool`, one of the tools [`is_post_tool`] names.
#[allow(clippy::too_many_arguments)]
pub(in crate::agent) async fn run_named_post<R, W>(
    server: &Server,
    tool: &str,
    id: &Value,
    args: &Value,
    reader: &mut R,
    framer: &mut Framer,
    pending: &mut std::collections::VecDeque<Frame>,
    stdout: &mut W,
) -> Result<ToolCallEnd, FailureCode>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    debug_assert!(is_post_tool(tool));
    let cancellation = tokio_util::sync::CancellationToken::new();
    // Boxed: the post's state machine is large (#725 added the dialog wait),
    // and held inline it overflowed a Windows debug test thread's stack. The
    // MCP loop runs on the main thread, whose stack is 1 MB on Windows.
    await_post(
        Box::pin(crate::tally::runtime::TOOL_CANCELLATION.scope(
            cancellation.clone(),
            // One wire-lock wait budget for the whole call (#697).
            crate::tally::runtime::with_operation_wire_budget(
                server.call_tool_response(tool, args.clone()),
            ),
        )),
        PostRequest {
            tool,
            id,
            args,
            cancellation: &cancellation,
        },
        server,
        reader,
        framer,
        pending,
        stdout,
    )
    .await
}

// Keep receiving cancellation and disconnect while a native approval or write
// is pending. A durable dispatch intent makes cancellation observational: the
// original future must finish its response journal and readback before we drop
// it. Before an intent, cancellation withdraws the post: nothing further is
// sent, no intent can be written, and the operation in flight is finished.
async fn await_post<R, W, F>(
    future: F,
    request: PostRequest<'_>,
    server: &Server,
    reader: &mut R,
    framer: &mut Framer,
    pending: &mut std::collections::VecDeque<Frame>,
    stdout: &mut W,
) -> Result<ToolCallEnd, FailureCode>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
    F: std::future::Future<Output = ToolResponse>,
{
    tokio::pin!(future);
    let mut phase = PostPhase::Running;
    let mut classifier_retry = tokio::time::interval(std::time::Duration::from_millis(10));
    classifier_retry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            // Do not let a continuously readable stdin starve the pending
            // approval/write future. Cancellation remains visible on every turn.
            frame = framer.read(reader, MAX_REQUEST_BYTES) => {
                let frame = match frame {
                    Ok(Some(frame)) => frame,
                    // Already withdrawn: the input ending changes nothing. The
                    // operation in flight is finished and the call answers as
                    // cancelled.
                    Ok(None) if phase == PostPhase::Withdrawing => {
                        let finished = future.as_mut().await;
                        return Ok(ToolCallEnd::Withdrawn {
                            request_trail: finished.egress.request_trail,
                        });
                    }
                    Ok(None) => return finish_interrupted_post(
                        future.as_mut(),
                        request,
                        server,
                        Some(ProtocolCode::StdioClientDisconnected.into()),
                        phase == PostPhase::Draining,
                    )
                    .await,
                    Err(error) => return finish_interrupted_post(future.as_mut(), request, server, Some(error), phase == PostPhase::Draining).await,
                };
                match service_frame_in_flight(server, stdout, pending, request.id, frame, true).await {
                    Ok(InFlightFrame::Serviced) => {}
                    Ok(InFlightFrame::CancelsInFlight) => {
                        if matches!(phase, PostPhase::Draining | PostPhase::Withdrawing) {
                            continue;
                        }
                        match post_dispatch_state(server, request.tool, request.args) {
                            PostDispatchState::NotDispatched => {
                                withdraw_post(server, &request);
                                phase = PostPhase::Withdrawing;
                            }
                            PostDispatchState::MayHaveDispatched if phase == PostPhase::Running => {
                                phase = PostPhase::Draining;
                            }
                            PostDispatchState::AdmissionBusy if phase == PostPhase::Running => {
                                phase = PostPhase::Classifying;
                            }
                            _ => {}
                        }
                    }
                    Err(error) => return finish_interrupted_post(future.as_mut(), request, server, Some(error), phase == PostPhase::Draining).await,
                }
            }
            // Keep servicing framed input while a concurrent admission holds
            // the durable snapshot lock. In particular, a ping must not wait
            // for the builder's Tally reads to finish.
            _ = classifier_retry.tick(), if phase == PostPhase::Classifying => {
                match post_dispatch_state(server, request.tool, request.args) {
                    PostDispatchState::NotDispatched => {
                        withdraw_post(server, &request);
                        phase = PostPhase::Withdrawing;
                    }
                    PostDispatchState::MayHaveDispatched => phase = PostPhase::Draining,
                    PostDispatchState::AdmissionBusy => {}
                }
            }
            // A withdrawn post's own answer is replaced by the cancellation's,
            // which keeps only its trail.
            response = &mut future, if phase != PostPhase::Classifying => {
                return Ok(if phase == PostPhase::Withdrawing {
                    ToolCallEnd::Withdrawn { request_trail: response.egress.request_trail }
                } else {
                    ToolCallEnd::Answered(Box::new(response))
                })
            }
        }
    }
}

/// What a frame read while a tool call is in flight asks of that call.
enum InFlightFrame {
    /// A `notifications/cancelled` naming the call in flight.
    CancelsInFlight,
    /// Anything else, already answered, queued or refused here.
    Serviced,
}

/// Frames `await_post` holds for later before it refuses more, and the count at
/// which `await_read` stops reading input until the call ends. A read does not
/// apply `post_import`'s 5 MB total, so what it holds is bounded by eight frames
/// of at most `MAX_REQUEST_BYTES` each (about 40 MB).
const PENDING_FRAME_LIMIT: usize = 8;

// A frame read while a tool call runs: a cancellation of a queued request is
// answered now (left behind its request, it would start that request first); a
// ping is answered now; anything else is queued. `refuse_when_full` keeps
// `post_import`'s bounds (refuse past eight frames or 5 MB); a read instead stops
// reading input once the queue is full, so the pipe holds the rest as it did
// before input was watched at all, and no request is refused for waiting.
async fn service_frame_in_flight<W: AsyncWrite + Unpin>(
    server: &Server,
    stdout: &mut W,
    pending: &mut std::collections::VecDeque<Frame>,
    in_flight: &Value,
    frame: Frame,
    refuse_when_full: bool,
) -> Result<InFlightFrame, FailureCode> {
    if let Some(target) = cancellation_target(&frame) {
        if target == *in_flight {
            return Ok(InFlightFrame::CancelsInFlight);
        }
        cancel_queued_request(server, stdout, pending, &target).await?;
        return Ok(InFlightFrame::Serviced);
    }
    if let Some(ping) = frame
        .as_ref()
        .ok()
        .and_then(|text| parse_request(text.clone()).ok())
        .filter(|request| request["method"] == "ping")
    {
        if let Some(ping_id) = ping.get("id") {
            if request_id_fits_response_cap(ping_id, server.settings.max_bytes) {
                finish_response(
                    server,
                    stdout,
                    ping_id.clone(),
                    Ok(json!({})),
                    None,
                    None,
                    false,
                )
                .await?;
            } else {
                refuse_pending_frame(server, stdout, frame).await?;
            }
        }
        return Ok(InFlightFrame::Serviced);
    }
    let queued_bytes: usize = pending
        .iter()
        .filter_map(|frame| frame.as_ref().ok())
        .map(String::len)
        .sum();
    let size = frame.as_ref().map_or(0, String::len);
    if refuse_when_full
        && (pending.len() >= PENDING_FRAME_LIMIT
            || queued_bytes.saturating_add(size) > MAX_REQUEST_BYTES)
    {
        refuse_pending_frame(server, stdout, frame).await?;
        return Ok(InFlightFrame::Serviced);
    }
    pending.push_back(frame);
    Ok(InFlightFrame::Serviced)
}

// Keep receiving input while a tool other than `post_import` runs (#554). A
// `notifications/cancelled` naming this call withdraws it: the tool's queued
// operations stop before the next one starts (never during one, since
// abandoning a request does not stop Tally), and the call is answered as
// withdrawn. A read either completes or is refused; a withdrawal never yields
// part of one. A closed input is NOT a withdrawal: a client may write its
// requests, close its side and still read the answers, so the call runs to
// completion as before and the session ends after it. An input that fails to
// read leaves nobody to answer, so the call stops before its next operation.
struct InFlightRead<'a> {
    id: &'a Value,
    cancellation: &'a tokio_util::sync::CancellationToken,
    /// False for the lab write tools: a withdrawal after a batch is written
    /// would refuse its mandatory readback, so they are never withdrawn.
    cancellable: bool,
}

/// How `await_read` ended: the call's own response, and whether the input
/// failed while it ran (the session then ends once the response is written).
struct ReadOutcome {
    response: ToolResponse,
    input_failed: Option<FailureCode>,
}

async fn await_read<R, W, F>(
    future: F,
    call: InFlightRead<'_>,
    server: &Server,
    reader: &mut R,
    framer: &mut Framer,
    pending: &mut std::collections::VecDeque<Frame>,
    stdout: &mut W,
) -> ReadOutcome
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
    F: std::future::Future<Output = ToolResponse>,
{
    tokio::pin!(future);
    let withdraw = || {
        if call.cancellable {
            call.cancellation.cancel();
        }
    };
    loop {
        tokio::select! {
            // The call first: one that is already done (a local tool) answers
            // before any later frame is read, so responses keep request order
            // and a terminal receipt failure still ends the session before
            // another request is served. Input is serviced only while it waits.
            biased;
            response = &mut future => return ReadOutcome { response, input_failed: None },
            // Past the queue limit, input is left in the pipe until the call ends.
            frame = framer.read(reader, MAX_REQUEST_BYTES), if pending.len() < PENDING_FRAME_LIMIT => {
                let interruption = match frame {
                    Ok(Some(frame)) => match service_frame_in_flight(server, stdout, pending, call.id, frame, false).await {
                        Ok(InFlightFrame::Serviced) => continue,
                        Ok(InFlightFrame::CancelsInFlight) => {
                            withdraw();
                            continue;
                        }
                        Err(error) => error,
                    },
                    // Closed input: finish the call; the session loop then ends.
                    Ok(None) => {
                        return ReadOutcome { response: future.as_mut().await, input_failed: None }
                    }
                    Err(error) => error,
                };
                // The input failed: stop before the next operation, let the one
                // in flight finish, answer it (the output may still work), and
                // then end the session.
                withdraw();
                let response = future.as_mut().await;
                return ReadOutcome { response, input_failed: Some(interruption) };
            }
        }
    }
}

/// A malformed request cannot have reached `post_import`; all valid requests
/// fail closed. Missing or unreadable history is an uncertain durable boundary
/// and therefore drains the existing future instead of dropping it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PostDispatchState {
    NotDispatched,
    MayHaveDispatched,
    AdmissionBusy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PostPhase {
    Running,
    Classifying,
    Draining,
    /// Cancelled before its intent: finishing the operation in flight.
    Withdrawing,
}

fn post_dispatch_state(server: &Server, tool: &str, args: &Value) -> PostDispatchState {
    match server.recorded_post_attempt(tool, args) {
        Ok(Some(false)) => PostDispatchState::NotDispatched,
        Ok(_) => PostDispatchState::MayHaveDispatched,
        Err(ToolFailure { code, .. }) if code == ImportFileCode::AdmissionBusy.as_str() => {
            PostDispatchState::AdmissionBusy
        }
        // Invalid cancellation arguments cannot name this post. The normal
        // request path therefore remains pre-intent and promptly cancellable.
        Err(_) => PostDispatchState::NotDispatched,
    }
}

async fn post_may_have_dispatched(server: &Server, tool: &str, args: &Value) -> bool {
    loop {
        match post_dispatch_state(server, tool, args) {
            PostDispatchState::NotDispatched => return false,
            // A concurrent build holds this lock across source reads. Keep the
            // post future suspended until its durable phase can be observed;
            // otherwise it could record a new intent after cancellation.
            PostDispatchState::AdmissionBusy => {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            PostDispatchState::MayHaveDispatched => return true,
        }
    }
}

async fn finish_interrupted_post<F>(
    mut future: std::pin::Pin<&mut F>,
    request: PostRequest<'_>,
    server: &Server,
    interruption: Option<FailureCode>,
    known_dispatched: bool,
) -> Result<ToolCallEnd, FailureCode>
where
    F: std::future::Future<Output = ToolResponse>,
{
    if known_dispatched || post_may_have_dispatched(server, request.tool, request.args).await {
        // The caller may be gone, but the original execution owns the only
        // response wire. Let the ordinary response path publish it if stdout
        // remains usable; no replacement post is created.
        return Ok(ToolCallEnd::Answered(Box::new(future.as_mut().await)));
    }
    // No intent: withdraw it, and finish the operation in flight rather than
    // abandon it. It starts no further operation and can write no intent (#725).
    withdraw_post(server, &request);
    let withdrawn = future.as_mut().await;
    match interruption {
        Some(error) => Err(error),
        None => Ok(ToolCallEnd::Withdrawn {
            request_trail: withdrawn.egress.request_trail,
        }),
    }
}

fn cancellation_target(frame: &Frame) -> Option<Value> {
    let request = parse_request(frame.as_ref().ok()?.clone()).ok()?;
    if request.get("id").is_none() && request["method"] == "notifications/cancelled" {
        request["params"].get("requestId").cloned()
    } else {
        None
    }
}

// Consume a queued cancellation while the current request is still pending.
// Leaving the notification behind its request would start that request first.
async fn cancel_queued_request<W: AsyncWrite + Unpin>(
    server: &Server,
    stdout: &mut W,
    pending: &mut std::collections::VecDeque<Frame>,
    target: &Value,
) -> Result<(), FailureCode> {
    let position = pending.iter().position(|frame| {
        frame
            .as_ref()
            .ok()
            .and_then(|text| parse_request(text.clone()).ok())
            .is_some_and(|request| request.get("id") == Some(target))
    });
    let Some(position) = position else {
        return Ok(());
    };
    let frame = pending.remove(position).expect("located pending frame");
    if !request_id_fits_response_cap(target, server.settings.max_bytes) {
        return refuse_pending_frame(server, stdout, frame).await;
    }
    let Ok(request) = frame.and_then(parse_request) else {
        return Ok(());
    };
    let is_tool = request["method"] == "tools/call";
    let args = request["params"]
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let name = request["params"]["name"].as_str().unwrap_or("unknown");
    if let Some(tool) = PostTool::of(name).filter(|_| is_tool) {
        // Cancelled before it started, it holds nothing: what an earlier call
        // left for this batch belongs to that call, and is left alone (#725).
        let response = server.finish_tool_response(
            name,
            &args,
            Utc::now(),
            server.cancelled_post_for_response(tool, &args),
        );
        return finish_response(
            server,
            stdout,
            target.clone(),
            Ok(response.value),
            Some(response.egress),
            response.recovery_batch_id,
            true,
        )
        .await;
    }
    let egress = is_tool.then(|| EgressContext {
        evidence: None,
        tool: name.into(),
        args_sha256: sha256_json(&args),
        company_guid: args
            .get("company_guid")
            .and_then(Value::as_str)
            .map(str::to_string),
        request_trail: None,
    });
    finish_response(
        server,
        stdout,
        target.clone(),
        Err(ToolRequestCode::RequestCancelled.into()),
        egress,
        None,
        is_tool,
    )
    .await
}

async fn refuse_pending_frame<W: AsyncWrite + Unpin>(
    server: &Server,
    stdout: &mut W,
    frame: Frame,
) -> Result<(), FailureCode> {
    let request = match frame {
        Ok(frame) => match parse_request(frame) {
            Ok(request) => request,
            Err((code, message)) => {
                return write_response(
                    stdout,
                    &json!({"jsonrpc":"2.0","id":null,"error":{"code":code,"message":message}}),
                    server.settings.max_bytes,
                )
                .await;
            }
        },
        Err((code, message)) => {
            return write_response(
                stdout,
                &json!({"jsonrpc":"2.0","id":null,"error":{"code":code,"message":message}}),
                server.settings.max_bytes,
            )
            .await;
        }
    };
    let Some(id) = request.get("id").cloned() else {
        if request["method"] == "tools/call" {
            let tool = request["params"]["name"].as_str().unwrap_or("unknown");
            let arguments = request["params"]
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            server.append_notification_refusal_egress(tool, &arguments)?;
        }
        return Ok(());
    };
    let response = if request_id_fits_response_cap(&id, server.settings.max_bytes) {
        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":ProtocolCode::StdioPendingRequestsExceeded.as_str()}})
    } else {
        json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":ProtocolCode::RequestIdTooLarge.as_str()}})
    };
    if request["method"] == "tools/call" {
        let tool = request["params"]["name"].as_str().unwrap_or("unknown");
        let arguments = request["params"]
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        return write_refusal_with_egress(
            server,
            stdout,
            EgressContext {
                evidence: None,
                tool: tool.to_string(),
                args_sha256: sha256_json(&arguments),
                company_guid: arguments
                    .get("company_guid")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                request_trail: None,
            },
            response,
        )
        .await;
    }
    write_response(stdout, &response, server.settings.max_bytes).await
}

async fn write_refusal_with_egress<W: AsyncWrite + Unpin>(
    server: &Server,
    stdout: &mut W,
    context: EgressContext,
    response: Value,
) -> Result<(), FailureCode> {
    let serialized = serialize_response(&response, server.settings.max_bytes)?;
    let receipt = server.append_framed_egress(context, &response, &serialized)?;
    stdout
        .write_all(serialized.as_bytes())
        .await
        .map_err(|_| ProtocolCode::StdioWriteFailed)?;
    stdout
        .flush()
        .await
        .map_err(|_| ProtocolCode::StdioFlushFailed)?;
    server.append_stdio_write_completed(receipt)?;
    Ok(())
}

fn parse_request(line: String) -> Result<Value, (i32, &'static str)> {
    let value: Value = serde_json::from_str(&line).map_err(|_| (-32700, "Parse error"))?;
    let valid = value.is_object()
        && value["jsonrpc"] == "2.0"
        && value["method"].is_string()
        && value.get("params").is_none_or(Value::is_object)
        && value
            .get("id")
            .is_none_or(|id| id.is_string() || id.is_i64() || id.is_u64());
    if valid {
        Ok(value)
    } else {
        Err((-32600, "Invalid Request"))
    }
}

async fn write_response<W: AsyncWrite + Unpin>(
    stdout: &mut W,
    response: &Value,
    max_bytes: usize,
) -> Result<(), FailureCode> {
    let serialized = serialize_response(response, max_bytes)?;
    stdout
        .write_all(serialized.as_bytes())
        .await
        .map_err(|_| ProtocolCode::StdioWriteFailed)?;
    stdout
        .flush()
        .await
        .map_err(|_| ProtocolCode::StdioFlushFailed.into())
}

fn serialize_response(response: &Value, max_bytes: usize) -> Result<String, FailureCode> {
    let serialized = format!("{response}\n");
    if serialized.len() > max_bytes {
        return Err(AgentResponseCode::TooLarge.into());
    }
    Ok(serialized)
}

#[cfg(test)]
#[path = "agent_protocol_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "agent_post_cancellation_tests.rs"]
mod post_cancellation_tests;

#[cfg(test)]
#[path = "agent_post_recovery_tests.rs"]
mod post_recovery_tests;
