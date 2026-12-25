//! Prepared response commitments and confirmed stdio write completion.
//! Completion confirms write_all and flush, never consumption by an MCP client.
use super::failure_code::EgressCode;
use super::*;

#[derive(Serialize)]
struct EgressReceipt<'a> {
    record_type: &'static str,
    receipt_id: String,
    ts: String,
    tool: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_name_sha256: Option<String>,
    args_sha256: String,
    company_guid: Option<String>,
    rows_prepared: usize,
    fields_prepared: Vec<String>,
    bytes_prepared: usize,
    enforced_bytes: usize,
    response_sha256: String,
    truncated: bool,
    redaction_preset: &'a str,
    /// The error the response carried, by whitelist (bridge#799).
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
    /// What each Tally send of the call was and how it ended (#918): the last
    /// 32 by kind, size, outcome and time, and a count of the rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    request_trail: Option<Value>,
}

/// The most window parts a receipt keeps: the last ones sent, the rest
/// counted.
const RECEIPT_WINDOW_PARTS: usize = 64;

/// The error a prepared response carried, kept beside its hash so that a
/// failure no client read (it ended after the client's timeout) can still be
/// diagnosed without sending it again (bridge#799). Taken by whitelist, never
/// by copying: the error code and its cause, each only when it is a code, and
/// a voucher window's timings key by key (dates, counts, bytes, milliseconds
/// and the failed request's kind). Never the message or any other field, so
/// the receipt keeps no row value and no text from Tally. `None` without a
/// code.
fn receipt_error(structured: &Value) -> Option<Value> {
    // A tool's error sits under `result`; a response withheld by the byte cap
    // carries its error at the top level.
    let error = match &structured["result"]["error"] {
        Value::Null => &structured["error"],
        error => error,
    };
    let code = receipt_code(&error["code"])?;
    let mut kept = json!({ "code": code });
    if let Some(cause) = receipt_code(&error["cause"]) {
        kept["cause"] = cause;
    }
    if let Some(window) = receipt_window(&error["window"]) {
        kept["window"] = window;
    }
    Some(kept)
}

/// A code is one of the three kinds Bridge's own codes are, at most 64 bytes:
/// a tool code (`vouchers_window_part_failed`), a tool code with a name after a
/// colon, such as the argument it refused (`argument_invalid:test`; see
/// [`argument_names`] for every name allowed there), or
/// one of the tax-audit engine's rule codes ([`RULE_CODES`]). Anything else, a
/// word in capitals or a space included, is not a code.
fn receipt_code(value: &Value) -> Option<Value> {
    value
        .as_str()
        .filter(|text| (1..=64).contains(&text.len()) && is_code(text))
        .map(|text| json!(text))
}

fn is_code(text: &str) -> bool {
    let tool_code = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    };
    match text.split_once(':') {
        Some((code, name)) => tool_code(code) && argument_names().contains(name),
        None => tool_code(text) || RULE_CODES.contains(&text),
    }
}

/// The names after a colon that are no tool's argument: the import
/// verification's `window_not_corroborated`, and the field a reader of the
/// protocol crate could not read
/// (`masters_row_field_invalid:master_id`), which is shown as an error's cause.
/// `every_whole_code_with_a_name_the_sources_write_is_kept_in_the_receipt`
/// fails for a code whose name is missing here.
const NAMES_OUTSIDE_THE_SCHEMAS: [&str; 18] = [
    "affects_stock",
    "allocate_non_revenue",
    "allocate_revenue",
    "alter_id",
    "batch_wise",
    "category",
    "cost_centres",
    "decimal_places",
    "for_payroll",
    "gst",
    "is_active",
    "is_batchwise_on",
    "is_integrated",
    "is_inventory_on",
    "is_optional",
    "is_simple_unit",
    "master_id",
    "window_not_corroborated",
];

/// The names a code may carry after its colon: every property, at any depth,
/// of a registered tool's published schema (the schema `validate_tool_arguments`
/// refuses an unknown argument by, before any code can name it), and
/// [`NAMES_OUTSIDE_THE_SCHEMAS`]. A set, not a shape, because a lower-case
/// party name or a number written in groups of three has a property name's
/// shape. A second colon is in no name.
fn argument_names() -> &'static std::collections::BTreeSet<String> {
    static NAMES: std::sync::OnceLock<std::collections::BTreeSet<String>> =
        std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names =
            std::collections::BTreeSet::from(NAMES_OUTSIDE_THE_SCHEMAS.map(str::to_string));
        let tools = super::catalog::registered_tool_definitions(true, true);
        for tool in tools.as_array().into_iter().flatten() {
            property_names(&tool["inputSchema"], &mut names);
        }
        names
    })
}

/// The property names at every depth of a schema: a refusal of a nested value
/// names its own property (`argument_invalid:bridge_txn_id`).
fn property_names(schema: &Value, names: &mut std::collections::BTreeSet<String>) {
    match schema {
        Value::Object(object) => {
            if let Some(properties) = object.get("properties").and_then(Value::as_object) {
                names.extend(properties.keys().cloned());
            }
            object
                .values()
                .for_each(|value| property_names(value, names));
        }
        Value::Array(items) => items.iter().for_each(|value| property_names(value, names)),
        _ => {}
    }
}

/// The rule codes the tax-audit engine refuses with: the only codes in
/// capitals a receipt keeps. A list, not a shape, because any shape that
/// admits `BIND-GROUP-UNKNOWN` also admits a voucher number or a name written
/// in capitals. `every_rule_code_the_tax_audit_crate_emits_is_listed` holds it
/// equal to the codes the engine's sources emit, so a new code fails that test
/// rather than going missing from a receipt.
const RULE_CODES: [&str; 63] = [
    "BIND-BOOK-DUPLICATE-ID",
    "BIND-COLLISION",
    "BIND-GROUP-UNKNOWN",
    "BIND-GUID-UNKNOWN",
    "BIND-ID-MALFORMED",
    "BIND-ID-UNUSED",
    "BIND-MASTERID-MISMATCH",
    "BIND-MASTERID-UNKNOWN",
    "BIND-NAME-UNKNOWN",
    "BIND-NO-MASTERID",
    "C1-date",
    "C1-format",
    "C1-handle",
    "C1-major",
    "C1-schema",
    "C1-size",
    "C10-education-date",
    "C11-blank-guid",
    "C11-repeated-guid",
    "C2-manifest",
    "C2-name",
    "C2-path",
    "C2-storage",
    "C2-symlink",
    "C3-content-hash",
    "C3-missing",
    "C3-size",
    "C3-stored-hash",
    "C4-dangling",
    "C4-duplicate-id",
    "C4-required",
    "C4-singleton",
    "C4-status-list",
    "C4-stock-summary",
    "C4-vtype-unresolved",
    "C5-books-from",
    "C5-client",
    "C5-identity",
    "C5-period",
    "C6-moved",
    "C6-status",
    "C6-unbracketed",
    "C7-coverage",
    "C7-gap",
    "C7-overlap",
    "C7-window",
    "C8-window",
    "C9-high-water",
    "C9-rows",
    "CFG-legacy-for-read",
    "CFG-mixed",
    "CFG-no-directory",
    "CFG-path",
    "CFG-period-outside-rules",
    "CFG-rules-year",
    "CFG-snapshot-for-read",
    "CFG-stock",
    "CFG-tally-pin",
    "FX-1",
    "PARTY-chain-incomplete",
    "RELATED-table-shape",
    "RELATED-tag-collision",
    "SPECIFIED-missing-figure",
];

fn receipt_date(value: &Value) -> Option<Value> {
    value
        .as_str()
        .filter(|text| {
            (1..=10).contains(&text.len())
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'-')
        })
        .map(|text| json!(text))
}

fn receipt_number(value: &Value) -> Option<Value> {
    value.is_u64().then(|| value.clone())
}

fn receipt_flag(value: &Value) -> Option<Value> {
    value.is_boolean().then(|| value.clone())
}

type ReceiptField = (&'static str, fn(&Value) -> Option<Value>);

/// Only `fields` of `value`, each only when its check passes.
fn receipt_object(value: &Value, fields: &[ReceiptField]) -> Option<Value> {
    let object = value.as_object()?;
    Some(Value::Object(
        fields
            .iter()
            .filter_map(|(name, keep)| {
                object
                    .get(*name)
                    .and_then(keep)
                    .map(|kept| ((*name).to_string(), kept))
            })
            .collect(),
    ))
}

fn receipt_tally(value: &Value) -> Option<Value> {
    receipt_object(
        value,
        &[("requests", receipt_number), ("ms", receipt_number)],
    )
}

fn receipt_failed(value: &Value) -> Option<Value> {
    receipt_object(value, &[("kind", receipt_code), ("ms", receipt_number)])
}

fn receipt_part(value: &Value) -> Option<Value> {
    receipt_object(
        value,
        &[
            ("from", receipt_date),
            ("to", receipt_date),
            ("after", receipt_number),
            ("through", receipt_number),
            ("served", receipt_flag),
            ("bytes", receipt_number),
            ("rows", receipt_number),
            ("ms", receipt_number),
        ],
    )
}

fn receipt_window(value: &Value) -> Option<Value> {
    let mut window = receipt_object(
        value,
        &[
            ("from", receipt_date),
            ("to", receipt_date),
            ("marks", receipt_tally),
            ("census", receipt_tally),
            ("failed", receipt_failed),
        ],
    )?;
    // The last parts are kept, since the failed one is the last sent; the
    // rest are counted. A response that already counted its parts instead of
    // listing them keeps that count.
    if let Some(parts) = value["parts"].as_array() {
        let omitted = parts.len().saturating_sub(RECEIPT_WINDOW_PARTS);
        window["parts"] = Value::Array(parts[omitted..].iter().filter_map(receipt_part).collect());
        if omitted > 0 {
            window["parts_omitted"] = json!(omitted);
        }
    } else if let Some(omitted) = receipt_number(&value["parts_omitted"]) {
        window["parts_omitted"] = omitted;
    }
    window
        .as_object()
        .is_some_and(|window| !window.is_empty())
        .then_some(window)
}

// Only a successfully persisted preparation can produce a completion token.
pub(super) struct PreparedReceipt {
    receipt_id: String,
    response_sha256: String,
    bytes: usize,
}

impl Server {
    pub(super) fn append_framed_egress(
        &self,
        context: EgressContext,
        response: &Value,
        serialized_response: &str,
    ) -> Result<PreparedReceipt, EgressCode> {
        let structured = response
            .get("result")
            .and_then(|result| result.get("structuredContent"));
        let rows_prepared = structured.and_then(response_row_count).unwrap_or_default();
        let truncated = structured
            .and_then(|value| value.get("truncated"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let fields_prepared = structured
            .map(agent_receipt_fields::released_fields)
            .unwrap_or_default();
        let path = self.settings.data_dir.join("agent-egress.jsonl");
        let (tool, tool_name_sha256) = receipt_tool_identity(&context.tool);
        let receipt = EgressReceipt {
            record_type: "response_prepared",
            receipt_id: uuid::Uuid::new_v4().to_string(),
            ts: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            tool,
            tool_name_sha256,
            args_sha256: context.args_sha256,
            company_guid: context
                .company_guid
                .as_deref()
                .and_then(egress::canonical_company_guid),
            rows_prepared,
            fields_prepared,
            bytes_prepared: serialized_response.len(),
            enforced_bytes: self.settings.max_bytes,
            response_sha256: sha256_hex(serialized_response.as_bytes()),
            truncated,
            redaction_preset: self.settings.redaction.label(),
            // A JSON-RPC error (a refused or withdrawn call, a batch's
            // recovery) has no structured content; its message is its code.
            error: structured.and_then(receipt_error).or_else(|| {
                receipt_code(&response["error"]["message"]).map(|code| json!({ "code": code }))
            }),
            request_trail: context.request_trail,
        };
        let line = serde_json::to_string(&receipt).map_err(|_| EgressCode::RecordWriteFailed)?;
        append_egress_line(&path, &line)?;
        Ok(PreparedReceipt {
            receipt_id: receipt.receipt_id,
            response_sha256: receipt.response_sha256,
            bytes: receipt.bytes_prepared,
        })
    }

    pub(super) fn append_notification_refusal_egress(
        &self,
        tool: &str,
        args: &Value,
    ) -> Result<(), EgressCode> {
        let refusal = "tools_call_notification_forbidden";
        let (tool, tool_name_sha256) = receipt_tool_identity(tool);
        let receipt = EgressReceipt {
            record_type: "notification_refused",
            receipt_id: uuid::Uuid::new_v4().to_string(),
            ts: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            tool,
            tool_name_sha256,
            args_sha256: sha256_json(args),
            company_guid: args
                .get("company_guid")
                .and_then(Value::as_str)
                .and_then(egress::canonical_company_guid),
            rows_prepared: 0,
            fields_prepared: Vec::new(),
            bytes_prepared: 0,
            enforced_bytes: self.settings.max_bytes,
            response_sha256: sha256_hex(refusal.as_bytes()),
            truncated: false,
            redaction_preset: self.settings.redaction.label(),
            error: None,
            request_trail: None,
        };
        let line = serde_json::to_string(&receipt).map_err(|_| EgressCode::RecordWriteFailed)?;
        append_egress_line(&self.settings.data_dir.join("agent-egress.jsonl"), &line)
    }

    pub(super) fn append_stdio_write_completed(
        &self,
        prepared: PreparedReceipt,
    ) -> Result<(), EgressCode> {
        let record = json!({
            "record_type": "stdio_write_completed",
            "receipt_id": prepared.receipt_id,
            "ts": Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            "response_sha256": prepared.response_sha256,
            "bytes_written": prepared.bytes,
        });
        append_egress_line(
            &self.settings.data_dir.join("agent-egress.jsonl"),
            &record.to_string(),
        )
    }
}

#[cfg(test)]
#[path = "agent_delivery_tests.rs"]
mod tests;
