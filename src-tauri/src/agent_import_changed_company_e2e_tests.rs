//! What verify_import and post_import answer for a saved batch whose recorded
//! company is not the one Tally shows now (#2776), over the simulator.

use super::*;

/// The saved batch with its recorded company edited, and the request for it.
fn saved_for_another_book(server: &Server, edit: impl FnOnce(&mut Value)) -> Value {
    let (line, args) = saved_batch(server);
    let mut record = serde_json::to_value(&line).unwrap();
    edit(&mut record["company"]);
    let path = server
        .imports_dir()
        .unwrap()
        .parent()
        .unwrap()
        .join("agent-import-ledger.jsonl");
    assert!(path.is_file());
    append_record(&path, &record);
    args
}

fn mark_sent(server: &Server, batch_id: &str) {
    let line = server
        .latest_import_snapshot(batch_id)
        .unwrap()
        .unwrap()
        .batch;
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    let _lock = server.lock_import_admission().unwrap();
    server
        .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_for(
            &line, &native, None,
        ))
        .unwrap();
}

/// The company checks alone: the refusal comes before any voucher is read, so
/// the sentinel is the only plan left and nothing past it is asked for.
fn company_checks() -> Vec<ScenarioPlan> {
    let mut plans = probe();
    plans.extend(verified_company());
    plans
}

async fn refused(tool: &str, sent_before: bool, edit: impl FnOnce(&mut Value)) -> Value {
    refused_within(None, tool, sent_before, edit).await
}

async fn refused_within(
    max_bytes: Option<usize>,
    tool: &str,
    sent_before: bool,
    edit: impl FnOnce(&mut Value),
) -> Value {
    let expected = company_checks().len();
    let simulator = SequenceSimulator::spawn(with_sentinel(company_checks())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    if let Some(max_bytes) = max_bytes {
        server.settings.max_bytes = max_bytes;
    }
    let args = saved_for_another_book(&server, edit);
    if sent_before {
        mark_sent(&server, args["batch_id"].as_str().unwrap());
    }
    let response = server.call_tool(tool, args).await;
    assert_eq!(sent(simulator).len(), expected, "{response}");
    let error = response["structuredContent"]["result"]["error"].clone();
    assert_eq!(error["code"], "company_identity_mismatch", "{response}");
    error
}

fn split_sibling(company: &mut Value) {
    company["company_number"] = json!("100005");
    company["books_from"] = json!("20250401");
}

#[tokio::test]
async fn verifying_an_unsent_batch_names_what_differs_and_the_way_on() {
    let error = refused("verify_import", false, split_sibling).await;
    assert_eq!(
        error["company_differs"],
        json!(["company_number", "books_from"])
    );
    assert_eq!(error["cause"], "unsent_batch_company_changed");
    let step = error["remediation"].as_str().unwrap();
    assert!(step.contains("may have imported its file"), "{step}");
    // Field names only: neither book's own details are repeated.
    let text = error.to_string();
    for own in ["100004", "100005", "20250401", GUID, "WR2 Unicode Lab"] {
        assert!(!text.contains(own), "{own}: {text}");
    }
}

#[tokio::test]
async fn verifying_a_sent_batch_is_never_told_to_build_again() {
    let error = refused("verify_import", true, |company| {
        company["name"] = json!("Another Book");
    })
    .await;
    assert_eq!(error["company_differs"], json!(["name"]));
    assert_eq!(error["cause"], "sent_batch_company_changed");
    let step = error["remediation"].as_str().unwrap();
    assert!(step.contains("do not build it again"), "{step}");
}

#[tokio::test]
async fn posting_an_unsent_batch_names_what_differs_and_the_way_on() {
    let error = refused("post_import", false, split_sibling).await;
    assert_eq!(
        error["company_differs"],
        json!(["company_number", "books_from"])
    );
    assert_eq!(error["cause"], "unsent_batch_company_changed");
    let step = error["next_step"].as_str().unwrap();
    assert!(step.contains("call the same tool again"), "{step}");
}

/// After a send the post's own message stands, with no step beside it (#1573);
/// what differs is still named.
#[tokio::test]
async fn posting_a_sent_batch_names_what_differs_and_sends_it_to_verification() {
    let error = refused("post_import", true, split_sibling).await;
    assert_eq!(
        error["company_differs"],
        json!(["company_number", "books_from"])
    );
    assert_eq!(error["cause"], "sent_batch_company_changed");
    assert_eq!(error.get("next_step"), None);
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("verify_import") && message.contains("never rebuild"),
        "{message}"
    );
}

#[tokio::test]
async fn a_batch_saved_without_its_company_says_so() {
    let error = refused("verify_import", false, |company| *company = Value::Null).await;
    assert_eq!(error["cause"], "batch_company_not_recorded");
    assert_eq!(error.get("company_differs"), None);
    let step = error["remediation"].as_str().unwrap();
    assert!(step.contains("Do not build it again"), "{step}");
}

/// The post checks the company again after its own verification passed, so a
/// book changed between the two reads is refused before anything is sent.
#[tokio::test]
async fn a_company_changed_after_the_verification_is_refused_before_the_post() {
    let listed = companies();
    assert_eq!(listed.matches("100004").count(), 1);
    let changed = listed.replace("100004", "109999");
    let mut plans = company_checks();
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    plans.extend([xml(changed.clone()), status(), xml(changed), status()]);
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_line, args) = saved_batch(&server);
    let before = journal(directory.path());
    let response = server.call_tool("post_import", args).await;
    assert_eq!(sent(simulator).len(), expected, "{response}");
    // The verification's own record alone: no attempt was recorded.
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "company_identity_mismatch", "{response}");
    assert_eq!(error["cause"], "unsent_batch_company_changed");
    assert_eq!(error["company_differs"], json!(["company_number"]));
    let step = error["next_step"].as_str().expect("a next step");
    assert!(
        step.contains("no record of sending this batch")
            && step.contains("only then build a new batch"),
        "{step}"
    );
}

/// Below the smallest budget that carries a step, both tools still name the
/// code and drop what differs, as they drop every other detail; at it, both
/// name it.
#[tokio::test]
async fn what_differs_is_dropped_only_below_the_step_budget() {
    let floor = crate::agent::REMEDIATION_MIN_RESPONSE_BUDGET;
    for tool in ["verify_import", "post_import"] {
        let below = refused_within(Some(floor - 1), tool, false, split_sibling).await;
        assert_eq!(below.get("company_differs"), None, "{tool}: {below}");
        assert_eq!(below.get("cause"), None, "{tool}: {below}");
        let at = refused_within(Some(floor), tool, false, split_sibling).await;
        assert_eq!(
            at["company_differs"],
            json!(["company_number", "books_from"]),
            "{tool}: {at}"
        );
    }
}
