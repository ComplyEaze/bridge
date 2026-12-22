//! #725 slice 1: a post dialog outlives the call that asked it. Driven through
//! `post_import` (and, for cancellation, through the stdio path every agent
//! post takes) against the protocol simulator where a call is involved, and on
//! the held approvals directly where only their rules are. The dialog is the
//! test-only seam, held open until a test answers it.
use super::*;
use crate::agent::agent_import::approval::{
    ApprovalBinding, Begin, Joined, KeptRefusalCode, PostApprovals, PreviewForm, CALL_BUDGET,
    CALL_CEILING, MAX_KEPT_REFUSALS, MEASURED_POST, MEASURED_REDEEM, MEASURED_REDEEM_VOUCHERS,
};
use crate::agent::agent_protocol::{run_post, serve_stdio, Framer, ToolCallEnd};
use crate::tally::agent_read_request::AgentReadRequest;
use crate::tally::approved_import::{
    Answered, ApprovedImport, DialogRefusal, MastersDialogRefusal, PendingPostApproval,
    PostDialogRefusal, UnderLockRefusal,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Bounds a wait on an event, only so that a hang fails instead of stalling
/// the run: nothing here is paced by it.
const HANG_GUARD: Duration = Duration::from_secs(120);

fn result(response: &Value) -> &Value {
    &response["structuredContent"]["result"]
}

fn intents(directory: &std::path::Path) -> usize {
    String::from_utf8(journal(directory))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|record| record["record_type"] == "dispatch_intent")
        .count()
}

const CANCEL_7: &[u8] =
    b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":{\"requestId\":7}}\n";

/// The two calls after a pending one, in both orders of click and call: `plans`
/// serves the first call's checks, then the posting call's fresh checks and
/// its dispatch up to the POST, whose index is returned.
fn pending_then_posted_plans() -> (Vec<ScenarioPlan>, usize) {
    let mut plans = before_approval();
    plans.extend(before_approval());
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    (plans, post_at)
}

/// The first call of a held dialog, left `pending` with nothing sent past its
/// checks and the dialog held for the next call.
async fn first_call_pending(
    server: &Server,
    directory: &std::path::Path,
    line: &ImportLedgerLine,
    args: &Value,
    scripted: &ScriptedApproval,
) {
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    assert_eq!(
        result(&pending)["dispatch"]["state"],
        "not_dispatched",
        "{pending}"
    );
    assert_eq!(result(&pending)["attempt_recorded"], false, "{pending}");
    assert_eq!(
        result(&pending)["approval"]["retry_after_s"],
        15,
        "the next call is due 15 s after a pending answer: {pending}"
    );
    assert_eq!(intents(directory), 0);
    assert!(
        server.post_approvals.holds(&line.batch_id),
        "the open dialog is held for the next call"
    );
}

/// What a posting call must leave: one intent for this batch, its clean
/// create, one dialog asked once, and the POST on the wire. The simulator's
/// script ends at the POST, so the readback after it is not served.
fn assert_posted_once(
    posted: &Value,
    directory: &std::path::Path,
    line: &ImportLedgerLine,
    scripted: &ScriptedApproval,
    observed: &[tally_protocol_simulator::ObservedRequest],
    post_at: usize,
) {
    assert_eq!(result(posted)["attempt_recorded"], true, "{posted}");
    assert_eq!(
        dispatch_intent(directory)["batch_id"],
        line.batch_id.as_str()
    );
    assert_journaled_clean_create(directory);
    assert_eq!(scripted.counts(), [1], "one dialog, asked once");
    assert!(observed.len() > post_at, "the POST was sent: {posted}");
}

/// A click that lands while no call waits is posted by the very next call
/// (#725 slice 2.0): that call checks the book afresh and posts exactly once.
/// Before, it only reported `approved`, and an agent that stopped there left
/// the batch unposted (L1-a, 28 Sep 2026: two calls after the click).
#[tokio::test]
async fn a_click_between_calls_is_posted_by_the_next_call() {
    let (plans, post_at) = pending_then_posted_plans();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    first_call_pending(&server, directory.path(), &line, &args, &scripted).await;

    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    let posted = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    assert_posted_once(
        &posted,
        directory.path(),
        &line,
        &scripted,
        &observed,
        post_at,
    );
}

/// Answered only once a second call has taken the held dialog to wait on it,
/// so the click lands inside that call's wait and never before it.
async fn click_while_joined(server: &Server, batch_id: &str, scripted: &ScriptedApproval) {
    answer_while_joined(server, batch_id, scripted, true).await;
}

/// `click_while_joined`, answered Yes or No.
async fn answer_while_joined(
    server: &Server,
    batch_id: &str,
    scripted: &ScriptedApproval,
    approved: bool,
) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !server.post_approvals.joined_for_test(batch_id) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("the second call joined the held dialog");
    scripted.answer(approved);
}

/// A click that lands while a later call waits on the dialog is reported by
/// that call, not posted: posting after a wait could run past the host's
/// timeout on a large book (#852). The report says to call again now, and
/// that call checks the book afresh and posts (#725 slice 2.0).
#[tokio::test]
async fn a_click_during_a_joining_call_is_reported_and_posted_by_the_next() {
    let (plans, post_at) = pending_then_posted_plans();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    first_call_pending(&server, directory.path(), &line, &args, &scripted).await;

    let (approved, ()) = tokio::join!(
        server.call_tool("post_import", args.clone()),
        click_while_joined(&server, &line.batch_id, &scripted)
    );
    assert_eq!(
        result(&approved)["approval"]["state"],
        "approved",
        "{approved}"
    );
    assert_eq!(
        result(&approved)["approval"]["retry_after_s"],
        0,
        "{approved}"
    );
    assert!(
        result(&approved)["approval"]["next_step"].is_string(),
        "{approved}"
    );
    assert_eq!(intents(directory.path()), 0);

    let posted = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    assert_posted_once(
        &posted,
        directory.path(),
        &line,
        &scripted,
        &observed,
        post_at,
    );
}

/// A No given while a later call waits on the dialog is that call's own
/// answer, not a kept one (#2516): it carries no `approval_answered_earlier`
/// cause and no step, like a No given in the box a call opened itself. A
/// waiting call's refusal is a plain code, so this pins the design.
#[tokio::test]
async fn a_decline_during_a_joining_call_carries_no_kept_cause() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    first_call_pending(&server, directory.path(), &line, &args, &scripted).await;

    let (declined, ()) = tokio::join!(
        server.call_tool("post_import", args),
        answer_while_joined(&server, &line.batch_id, &scripted, false)
    );
    let observed = sent(simulator);
    let error = &result(&declined)["error"];
    assert_eq!(error["code"], "import_approval_declined", "{declined}");
    assert!(error.get("cause").is_none(), "{declined}");
    assert!(error.get("next_step").is_none(), "{declined}");
    assert_eq!(scripted.counts(), [1]);
    assert_eq!(observed.len(), before_approval().len());
    assert_eq!(intents(directory.path()), 0);
}

/// Answered in its call, but too late for the measured post to fit: the call
/// returns `approved` and sends nothing past its checks; the next call checks
/// again and posts (#725, the in-call rule through a real call).
#[tokio::test]
async fn an_answer_too_late_for_its_call_is_posted_by_the_next() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    // A post measured at the whole ceiling never fits in the answering call.
    server.post_approvals = std::sync::Arc::new(PostApprovals::with_measured_post(
        directory.path(),
        CALL_CEILING,
    ));
    let (_, args) = saved_batch(&server);
    let approved = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&approved)["approval"]["state"],
        "approved",
        "{approved}"
    );
    assert_eq!(intents(directory.path()), 0);
    let posted = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    assert_eq!(result(&posted)["attempt_recorded"], true, "{posted}");
    assert_journaled_clean_create(directory.path());
    assert!(observed.len() > post_at, "{posted}");
}

/// A second call while the dialog is open waits on the same dialog: no second
/// dialog is ever shown for one batch, and a decline ends it with no intent.
#[tokio::test]
async fn a_second_call_joins_the_open_dialog_and_a_decline_ends_it() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    for _ in 0..2 {
        let pending = SCRIPTED_APPROVAL
            .scope(
                scripted.clone(),
                server.call_tool("post_import", args.clone()),
            )
            .await;
        assert_eq!(
            result(&pending)["approval"]["state"],
            "pending",
            "{pending}"
        );
    }
    scripted.answer(false);
    let declined = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    assert_eq!(
        result(&declined)["error"]["code"],
        "import_approval_declined",
        "{declined}"
    );
    assert_eq!(scripted.counts(), [1]);
    assert_eq!(observed.len(), before_approval().len());
    assert_eq!(intents(directory.path()), 0);
}

/// `saved_batch` under another id: a second batch for the same company.
fn saved_other_batch(server: &Server, saved: &ImportLedgerLine) -> Value {
    let mut line = saved.clone();
    line.batch_id = "bridge-00000000-0000-4000-8000-000000000586".into();
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &line.vouchers,
        &line.batch_id,
    );
    line.sha256 = sha256_hex(rendered.as_bytes());
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
    json!({"company_guid":GUID,"batch_id":line.batch_id})
}

/// One process holds one batch's dialog or approval at a time. Another batch
/// is refused before any Tally request, and the first is left as it was.
#[tokio::test]
async fn another_batch_is_refused_while_one_waits_for_its_person() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let other = saved_other_batch(&server, &line);
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    let busy = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", other),
        )
        .await;
    assert_eq!(
        result(&busy)["error"]["code"],
        "post_approval_busy",
        "{busy}"
    );
    let still = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    assert_eq!(result(&still)["approval"]["state"], "pending", "{still}");
    assert_eq!(observed.len(), before_approval().len());
    assert_eq!(scripted.counts(), [1]);
}

/// Wait until a held dialog's answer has been stamped by its task. Bounded
/// only so that a hang fails (#2551): a dialog that is no longer held is never
/// stamped, which fails the test, and a slow runner only waits longer.
async fn until_answered(server: &Server, batch_id: &str) {
    tokio::time::timeout(HANG_GUARD, async {
        while !server.post_approvals.answered_for_test(batch_id) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("the held dialog's answer was stamped");
}

/// A No given while no call waits is not lost (#725): the same batch's next
/// call returns `import_approval_declined`, sends nothing past the first call's
/// checks, and does not ask the person again.
#[tokio::test]
async fn a_decline_between_calls_is_returned_to_the_next_call_not_asked_again() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    scripted.answer(false);
    until_answered(&server, &line.batch_id).await;
    let declined = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(
        result(&declined)["error"]["code"],
        "import_approval_declined",
        "{declined}"
    );
    assert_eq!(scripted.counts(), [1], "the person was not asked again");
    assert_eq!(observed.len(), before_approval().len());
    assert_eq!(intents(directory.path()), 0);
    assert!(!server.post_approvals.holds(&line.batch_id));
}

/// Two batches refused between calls each read their own No (#725): the
/// second batch's refusal does not replace the first's, and neither person is
/// asked again.
#[tokio::test]
async fn two_batches_refused_between_calls_each_read_their_own_no() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, first_args) = saved_batch(&server);
    let second_args = saved_other_batch(&server, &line);
    let second_batch = second_args["batch_id"].as_str().unwrap().to_string();
    let first = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            first.clone(),
            server.call_tool("post_import", first_args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    first.answer(false);
    until_answered(&server, &line.batch_id).await;
    let second = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            second.clone(),
            server.call_tool("post_import", second_args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    second.answer(false);
    until_answered(&server, &second_batch).await;
    let first_again = SCRIPTED_APPROVAL
        .scope(first.clone(), server.call_tool("post_import", first_args))
        .await;
    let second_again = SCRIPTED_APPROVAL
        .scope(second.clone(), server.call_tool("post_import", second_args))
        .await;
    let observed = sent(simulator);
    for (again, scripted) in [(&first_again, &first), (&second_again, &second)] {
        assert_eq!(
            result(again)["error"]["code"],
            "import_approval_declined",
            "{again}"
        );
        assert_eq!(scripted.counts(), [1], "not asked again");
    }
    assert_eq!(observed.len(), 2 * before_approval().len());
    assert_eq!(intents(directory.path()), 0);
}

/// A dialog declined while no call waited no longer blocks other batches: the
/// next call, for another batch, settles it and asks about its own. The
/// declined batch's own next call still reads its No, and is not asked again.
#[tokio::test]
async fn a_dialog_declined_while_nobody_waits_does_not_block_another_batch() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let other = saved_other_batch(&server, &line);
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    scripted.answer(false);
    until_answered(&server, &line.batch_id).await;
    let asked = ScriptedApproval::declining();
    let declined = SCRIPTED_APPROVAL
        .scope(asked.clone(), server.call_tool("post_import", other))
        .await;
    let again = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(
        result(&declined)["error"]["code"],
        "import_approval_declined",
        "the other batch was asked, not refused as busy: {declined}"
    );
    assert_eq!(asked.counts(), [1]);
    assert_eq!(
        result(&again)["error"]["code"],
        "import_approval_declined",
        "the declined batch read its No: {again}"
    );
    assert_eq!(scripted.counts(), [1], "and was not asked again");
    assert_eq!(observed.len(), 2 * before_approval().len());
    // #2516: only the kept No says it is one. The No given in its own call
    // carries no cause and no step, and apart from the cause and step the two
    // answers are byte-equal: same code, message and attempt_recorded.
    let asked_error = &result(&declined)["error"];
    assert!(asked_error.get("cause").is_none(), "{declined}");
    assert!(asked_error.get("next_step").is_none(), "{declined}");
    let mut kept_error = result(&again)["error"].clone();
    assert_eq!(kept_error["cause"], "approval_answered_earlier", "{again}");
    assert_eq!(
        kept_error["next_step"].as_str(),
        crate::agent::refusal_remediation("approval_answered_earlier"),
        "{again}"
    );
    let kept = kept_error.as_object_mut().unwrap();
    kept.remove("cause");
    kept.remove("next_step");
    assert_eq!(&kept_error, asked_error);
    for field in ["attempt_recorded", "dispatch_response"] {
        assert_eq!(result(&again)[field], result(&declined)[field], "{field}");
    }
}

/// An approval's time runs from the click, not from whichever call collects
/// it: one clicked and left past its time lapses with a note, and the next
/// call asks the person again.
#[tokio::test]
async fn an_approval_left_past_its_time_is_asked_again() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    server.post_approvals = std::sync::Arc::new(PostApprovals::with_ttl(
        directory.path(),
        Duration::from_millis(200),
    ));
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let asked_again = ScriptedApproval::declining();
    let declined = SCRIPTED_APPROVAL
        .scope(asked_again.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(
        result(&declined)["error"]["code"],
        "import_approval_declined",
        "the old click was not used: {declined}"
    );
    assert_eq!(asked_again.counts(), [1]);
    assert_eq!(intents(directory.path()), 0);
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "approval_expired"
    );
    assert_eq!(observed.len(), 2 * before_approval().len());
}

/// After a revocation (a cancelled call), a click on the old dialog approves
/// nothing: its task was aborted, which closed it, and its answer is never
/// read. The next call asks again, and a decline there leaves no intent.
#[tokio::test]
async fn a_click_after_revocation_approves_nothing() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let batch_id = args["batch_id"].as_str().unwrap().to_string();
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    assert!(scripted.is_waiting(), "the dialog is open");
    server.post_approvals.revoke(&batch_id, "request_cancelled");
    tokio::task::yield_now().await;
    assert!(!scripted.is_waiting(), "revoking closed the dialog");
    scripted.answer(true);
    let asked_again = ScriptedApproval::declining();
    let declined = SCRIPTED_APPROVAL
        .scope(asked_again.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(
        result(&declined)["error"]["code"],
        "import_approval_declined",
        "{declined}"
    );
    assert_eq!(asked_again.counts(), [1], "the next call asked afresh");
    assert_eq!(intents(directory.path()), 0);
    assert_eq!(observed.len(), 2 * before_approval().len());
}

/// A call withdrawn while it waits on the dialog stops waiting at once,
/// answers `request_cancelled` rather than `pending`, and closes the dialog it
/// had started.
// The call waits on the dialog under a timer, which in tests is 300 ms from the
// call's start and never less than 50 ms. Once slow reads had used the 300 ms, a
// withdrawal made from this task on the dialog's open signal could come after
// that timer, and the call then answered `pending` (#2212). So the dialog
// withdraws the call itself as it opens, on its own task, and first holds its
// thread past the call's whole budget, as a slow runner would: the timer has
// run out when the call looks at its wait again, and the withdrawal still
// wins, since that wait is biased to it.
//
// current_thread, which that hold relies on: no other task, the call's
// included, runs while the dialog's task holds the thread. The hold is a lower
// bound, which a slow runner only lengthens, and the outcome is the same
// without it: it only makes the timer ready beside the withdrawal. The close of
// the dialog is awaited as its own event (#2551), not assumed from the order
// in which the runtime polls the two tasks.
#[tokio::test(flavor = "current_thread")]
async fn a_call_withdrawn_while_it_waits_closes_its_dialog() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let withdrawn = tokio_util::sync::CancellationToken::new();
    let scripted = ScriptedApproval::held_after({
        let withdrawn = withdrawn.clone();
        move || {
            std::thread::sleep(CALL_BUDGET + Duration::from_millis(10));
            withdrawn.cancel();
        }
    });
    let post = crate::tally::runtime::TOOL_CANCELLATION.scope(
        withdrawn.clone(),
        SCRIPTED_APPROVAL.scope(scripted.clone(), server.call_tool("post_import", args)),
    );
    // The bound only stops a hang, since every wait here is on an event.
    let response = tokio::time::timeout(HANG_GUARD, post)
        .await
        .expect("the withdrawn call stops");
    let observed = sent_after(simulator, &response);
    assert_eq!(
        result(&response)["error"]["code"],
        "request_cancelled",
        "{response}"
    );
    assert_eq!(scripted.counts(), [1], "the post dialog opened once");
    assert!(scripted.reviews().is_empty(), "no other dialog was asked");
    // Nothing answers this dialog, so only the withdrawn call's abort ends its
    // wait; the bound only stops a hang.
    tokio::time::timeout(HANG_GUARD, async {
        scripted.opened().await;
        scripted.closed().await;
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "the post dialog did not open, or was not closed, within {HANG_GUARD:?} of the call's answer: {response}"
        )
    });
    assert!(!scripted.is_waiting(), "the dialog was closed");
    assert!(!server.post_approvals.holds(&line.batch_id));
    assert_eq!(observed.len(), before_approval().len());
    assert_eq!(intents(directory.path()), 0);
}

/// An answer and a withdrawal ready together, in a call where an approval
/// would be kept for the next call: the withdrawal wins, and nothing is kept
/// (#725, the biased wait and the held-under-lock refusal). The test drives the
/// call itself, so the answer and the cancellation are both ready when it is
/// next polled; repeated, since the pick between two ready arms is what is
/// under test.
// current_thread, which `closed()` relies on: the dialog's task finishes in the
// poll that closes it, before this task runs again.
//
// Each repeat is decided alone, from `answer` to the end of its call, with no
// other call polled. Before it, a call is only driven to its open dialog, which
// waits on the repeat's own simulator (its own port) and decides nothing; the
// 16 calls are driven side by side on this task, and the moment a call's dialog
// opens it is decided; no call is polled after its dialog has opened.
#[tokio::test(flavor = "current_thread")]
async fn an_answer_arriving_with_the_cancellation_is_not_kept() {
    use std::future::Future;
    use std::pin::Pin;
    use std::task::Poll;
    const REPEATS: usize = 16;
    /// Names the repeat being driven or decided, if a panic happens meanwhile.
    struct Polling(usize);
    impl Drop for Polling {
        fn drop(&mut self) {
            if std::thread::panicking() {
                eprintln!("repeat {}: panicked while it was driven or decided", self.0);
            }
        }
    }
    struct Repeat {
        simulator: std::cell::RefCell<Option<SequenceSimulator>>,
        directory: tempfile::TempDir,
        server: Server,
        line: ImportLedgerLine,
        args: Value,
        scripted: ScriptedApproval,
        withdrawn: tokio_util::sync::CancellationToken,
    }
    let mut repeats = Vec::new();
    for _ in 0..REPEATS {
        let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let mut server = server_at(simulator.address(), directory.path());
        // Never fits: an answer would be held for the next call, not posted.
        server.post_approvals = std::sync::Arc::new(PostApprovals::with_measured_post(
            directory.path(),
            CALL_CEILING,
        ));
        let (line, args) = saved_batch(&server);
        repeats.push(Repeat {
            simulator: std::cell::RefCell::new(Some(simulator)),
            directory,
            server,
            line,
            args,
            scripted: ScriptedApproval::held(),
            withdrawn: tokio_util::sync::CancellationToken::new(),
        });
    }
    let mut calls: Vec<Pin<Box<dyn Future<Output = Value> + '_>>> = repeats
        .iter()
        .map(|repeat| {
            let call: Pin<Box<dyn Future<Output = Value> + '_>> =
                Box::pin(crate::tally::runtime::TOOL_CANCELLATION.scope(
                    repeat.withdrawn.clone(),
                    SCRIPTED_APPROVAL.scope(
                        repeat.scripted.clone(),
                        repeat.server.call_tool("post_import", repeat.args.clone()),
                    ),
                ));
            call
        })
        .collect();
    let mut dialogs: Vec<Pin<Box<dyn Future<Output = ()> + '_>>> = repeats
        .iter()
        .map(|repeat| {
            let dialog: Pin<Box<dyn Future<Output = ()> + '_>> = Box::pin(repeat.scripted.opened());
            dialog
        })
        .collect();
    let mut decided = [false; REPEATS];
    for _ in 0..REPEATS {
        // Drive the calls that have not been decided until one more dialog is
        // open, and stop at once: that call is not polled again before its
        // deciding part. Every wait is on an event, so a slow runner only slows
        // the test; the bound stops a hang.
        let number = tokio::time::timeout(
            HANG_GUARD,
            std::future::poll_fn(|cx| {
                for number in 0..REPEATS {
                    if decided[number] {
                        continue;
                    }
                    let _polling = Polling(number);
                    // The dialog first: a call whose dialog has opened must not be
                    // polled again, because its wait for the answer is bounded and a
                    // call polled after that bound returns pending, not at its dialog.
                    // The dialog's task runs while this task waits, so a call that
                    // entered its wait in the last pass is seen open at the start of
                    // the next.
                    if dialogs[number].as_mut().poll(cx).is_ready() {
                        return Poll::Ready(number);
                    }
                    if let Poll::Ready(response) = calls[number].as_mut().poll(cx) {
                        panic!("repeat {number}: the call ended early: {response}");
                    }
                }
                Poll::Pending
            }),
        )
        .await
        .unwrap_or_else(|_| {
            let stuck: Vec<usize> = (0..REPEATS).filter(|number| !decided[*number]).collect();
            panic!("the calls of repeats {stuck:?} did not open their dialogs")
        });
        decided[number] = true;
        let _polling = Polling(number);
        let repeat = &repeats[number];
        // Answer, and let the dialog's task take it, without polling the
        // call. On this current-thread runtime the task drops its end of
        // the answer and runs to its end in one poll, so once `closed`
        // resolves its answer is ready for the call's next poll.
        tokio::time::timeout(HANG_GUARD, async {
            repeat.scripted.answer(true);
            repeat.scripted.closed().await;
        })
        .await
        .unwrap_or_else(|_| panic!("repeat {number}: the dialog's task took the answer"));
        repeat.withdrawn.cancel();
        let response = calls[number].as_mut().await;
        let _ = sent(repeat.simulator.borrow_mut().take().unwrap());
        assert_eq!(
            result(&response)["error"]["code"],
            "request_cancelled",
            "repeat {number}: {response}"
        );
        assert!(
            !repeat.server.post_approvals.holds(&repeat.line.batch_id),
            "repeat {number}: nothing kept"
        );
        assert_eq!(intents(repeat.directory.path()), 0, "repeat {number}");
    }
}

/// The wait itself: with an answer and a withdrawal both ready, the withdrawal
/// is taken, every time.
#[tokio::test]
async fn the_wait_takes_a_ready_withdrawal_over_a_ready_answer() {
    for _ in 0..32 {
        let dialog = approved_dialog(1).await;
        tokio::time::timeout(Duration::from_secs(5), async {
            while dialog.answered().is_none() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("the approving dialog was answered");
        let withdrawn = tokio_util::sync::CancellationToken::new();
        withdrawn.cancel();
        let waited = crate::tally::runtime::TOOL_CANCELLATION
            .scope(withdrawn, wait_for_answer(dialog, Duration::from_secs(5)))
            .await;
        assert!(matches!(waited, Waited::Cancelled));
    }
}

/// The wait stops as soon as its call is withdrawn, well inside its budget,
/// and the dialog it held is closed.
#[tokio::test]
async fn the_wait_stops_at_a_withdrawal() {
    let scripted = ScriptedApproval::held();
    let dialog = SCRIPTED_APPROVAL
        .scope(scripted.clone(), async {
            PendingPostApproval::ask(
                "<ENVELOPE/>".into(),
                "Synthetic preview".into(),
                vec![bridge_tally_core::TallyDate::parse("20260901").unwrap()],
                high_water_read(),
                high_water_read(),
                cash_binding(),
                None,
                high_water_read(),
                high_water_read(),
                None,
            )
        })
        .await;
    let withdrawn = tokio_util::sync::CancellationToken::new();
    let cancel = {
        let withdrawn = withdrawn.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            withdrawn.cancel();
        }
    };
    let wait = crate::tally::runtime::TOOL_CANCELLATION.scope(
        withdrawn.clone(),
        wait_for_answer(dialog, Duration::from_secs(30)),
    );
    let (waited, ()) =
        tokio::time::timeout(Duration::from_secs(2), async { tokio::join!(wait, cancel) })
            .await
            .expect("stopped at the withdrawal, not at the budget");
    assert!(matches!(waited, Waited::Cancelled));
    tokio::task::yield_now().await;
    assert!(!scripted.is_waiting(), "the dialog was closed");
}

/// Holding a dialog or an approval is refused, and nothing held, once the
/// asking call has been withdrawn.
#[tokio::test]
async fn nothing_is_held_for_a_withdrawn_call() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let withdrawn = tokio_util::sync::CancellationToken::new();
    withdrawn.cancel();
    let dialog = approved_dialog(1).await;
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    let held = crate::tally::runtime::TOOL_CANCELLATION
        .scope(withdrawn.clone(), async {
            approvals.hold_pending(&line.batch_id, binding.clone(), dialog, native)
        })
        .await;
    assert_eq!(
        held.err(),
        Some(FailureCode::from(ToolRequestCode::RequestCancelled))
    );
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Ask(_)));
    let (request, answered, native) = granted(&line, 1).await;
    let held = crate::tally::runtime::TOOL_CANCELLATION
        .scope(withdrawn, async {
            approvals.hold_approved(&line.batch_id, binding, request, native, answered)
        })
        .await;
    assert_eq!(
        held.err(),
        Some(FailureCode::from(ToolRequestCode::RequestCancelled))
    );
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Ask(_)));
}

/// A held dialog whose task ended with no answer (it panicked or was aborted)
/// can never be answered, so it is let go: another batch is asked, not refused
/// as busy.
#[tokio::test]
async fn a_dialog_that_ended_unanswered_does_not_block_another_batch() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let dialog = dialog_with(
        ScriptedApproval::approving_after(|| panic!("the dialog ended without an answer")),
        1,
    )
    .await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while dialog.refusal().is_none() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("the dialog's task ended");
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    approvals
        .hold_pending(
            &line.batch_id,
            binding_of(&line, "Synthetic preview"),
            dialog,
            native,
        )
        .unwrap();
    assert!(matches!(
        approvals.begin("bridge-00000000-0000-4000-8000-000000000586"),
        Begin::Ask(_)
    ));
    assert!(!approvals.holds(&line.batch_id));
    assert!(
        approvals.lapse_note(&line.batch_id).is_none(),
        "an unanswered dialog leaves no note to read as approved"
    );
    // Its own batch's next call reads why, and is not asked again.
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Refused(code) if code.code() == "import_approval_unavailable"
    ));
}

/// A batch id no test keeps a refusal for.
const OTHER: &str = "bridge-00000000-0000-4000-8000-000000000999";

/// Hold, for `batch_id`, a dialog the person has already declined.
async fn hold_declined(approvals: &PostApprovals, line: &ImportLedgerLine, batch_id: &str) {
    let dialog = dialog_with(ScriptedApproval::declining(), 1).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while dialog.refusal().is_none() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("the dialog was declined");
    let native = native_post_request(line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    approvals
        .hold_pending(
            batch_id,
            binding_of(line, "Synthetic preview"),
            dialog,
            native,
        )
        .unwrap();
}

/// A refusal no call has read is returned once, to its own batch's next call,
/// and a withdrawal of that batch drops it. It never holds the slot: another
/// batch is asked throughout, and nothing is left held after the withdrawal.
#[tokio::test]
async fn a_kept_refusal_is_returned_once_and_a_withdrawal_drops_it() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    hold_declined(&approvals, &line, &line.batch_id).await;
    assert!(
        matches!(approvals.begin(OTHER), Begin::Ask(_)),
        "it blocks no other batch"
    );
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Refused(code) if code.code() == "import_approval_declined"
    ));
    assert!(
        matches!(approvals.begin(&line.batch_id), Begin::Ask(_)),
        "returned once"
    );

    hold_declined(&approvals, &line, &line.batch_id).await;
    assert!(matches!(approvals.begin(OTHER), Begin::Ask(_)));
    approvals.revoke(&line.batch_id, "request_cancelled");
    assert!(
        matches!(approvals.begin(&line.batch_id), Begin::Ask(_)),
        "a withdrawal drops it"
    );
    assert!(!approvals.holds(&line.batch_id));
    assert!(
        matches!(approvals.begin(OTHER), Begin::Ask(_)),
        "nothing is left held"
    );
}

/// Every kept refusal, a timeout and an unanswered end as well as a No, keeps
/// its own code and carries the kept cause, whose step both tools give (#2516).
/// A plain code made into a failure carries no cause, as before. The kept
/// timeout is pinned here only: no scripted dialog times out, and none was
/// seen live.
#[test]
fn a_kept_refusal_keeps_its_code_and_carries_the_kept_cause() {
    for (refusal, code) in [
        (
            DialogRefusal::Post(PostDialogRefusal::Declined),
            "import_approval_declined",
        ),
        (
            DialogRefusal::Post(PostDialogRefusal::TimedOut),
            "import_approval_timed_out",
        ),
        (
            DialogRefusal::Post(PostDialogRefusal::Unavailable),
            "import_approval_unavailable",
        ),
        (
            DialogRefusal::Masters(MastersDialogRefusal::Declined),
            "master_approval_declined",
        ),
        (
            DialogRefusal::Masters(MastersDialogRefusal::TimedOut),
            "master_approval_timed_out",
        ),
    ] {
        let failure = crate::agent::ToolFailure::from(KeptRefusalCode::kept_for_test(refusal));
        assert_eq!(failure.code, code);
        assert_eq!(failure.cause, Some("approval_answered_earlier"), "{code}");
        let step = crate::agent::remediation_for(code, failure.cause).unwrap();
        assert_eq!(
            Some(step),
            crate::agent::refusal_remediation("approval_answered_earlier"),
            "{code}"
        );
        assert!(step.contains("same batch_id"), "{step}");
        // The ruling's two other claims: no box was shown in this call, and
        // nothing was sent.
        assert!(
            step.starts_with("This call showed no approval box."),
            "{step}"
        );
        assert!(step.contains("Nothing was sent."), "{step}");
        let plain = crate::agent::ToolFailure::from(code.to_string());
        assert_eq!(plain.cause, None, "{code}");
    }
}

/// Kept refusals age out with the approval limit, and past the cap the oldest
/// is dropped: that batch is asked again, and the others still read their No.
#[tokio::test]
async fn kept_refusals_age_out_and_the_oldest_goes_past_the_cap() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::with_ttl(directory.path(), Duration::from_millis(100));
    // Kept while fresh, then aged out.
    hold_declined(&approvals, &line, &line.batch_id).await;
    assert!(matches!(approvals.begin(OTHER), Begin::Ask(_)));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        matches!(approvals.begin(&line.batch_id), Begin::Ask(_)),
        "aged out"
    );
    // The age runs from the click, not from the later call that notices it.
    hold_declined(&approvals, &line, &line.batch_id).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        matches!(approvals.begin(&line.batch_id), Begin::Ask(_)),
        "aged from the click"
    );
    assert!(!approvals.holds(&line.batch_id));

    let approvals = PostApprovals::new(directory.path());
    let batch = |i: usize| format!("bridge-00000000-0000-4000-8000-{i:012}");
    for i in 0..=MAX_KEPT_REFUSALS {
        hold_declined(&approvals, &line, &batch(i)).await;
        assert!(matches!(approvals.begin(OTHER), Begin::Ask(_)));
    }
    assert!(
        matches!(approvals.begin(&batch(0)), Begin::Ask(_)),
        "the oldest was dropped"
    );
    for kept in [batch(1), batch(MAX_KEPT_REFUSALS)] {
        assert!(matches!(
            approvals.begin(&kept),
            Begin::Refused(code) if code.code() == "import_approval_declined"
        ));
    }
}

/// An approval collected by a joined call too late for its post to fit reports
/// what is left of it, counted from the click, not the whole window, and tells
/// the agent to call again at once.
///
/// The approval lives `TTL`, and the second call starts `AFTER_CLICK` after the
/// click, so counted from the click at most `TTL - AFTER_CLICK` is left (8 s,
/// whole seconds rounded down), while counted from the call a call that reads
/// it within a second would show 9 or 10. `TTL` leaves room for a slow mode probe
/// in that call (one took 2.4 s on a Windows runner, #2710): the approval must
/// still be held when the call reads it. A call slower than about a second no
/// longer tells the two apart; only a controlled clock would.
#[tokio::test]
async fn an_approval_reports_the_time_left_since_its_click() {
    const TTL: Duration = Duration::from_secs(10);
    const AFTER_CLICK: Duration = Duration::from_millis(1_600);
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    // A redeem measured at the whole ceiling never fits in the joining call,
    // so that call reports the approval instead of posting it.
    server.post_approvals = std::sync::Arc::new(
        PostApprovals::with_ttl(directory.path(), TTL).with_measured_redeem(CALL_CEILING),
    );
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    tokio::time::sleep(AFTER_CLICK).await;
    let approved = server.call_tool("post_import", args).await;
    let _ = sent(simulator);
    assert_eq!(
        result(&approved)["approval"]["state"],
        "approved",
        "{approved}"
    );
    let left = result(&approved)["approval"]["expires_in_s"]
        .as_u64()
        .unwrap();
    assert!(
        left <= (TTL - AFTER_CLICK).as_secs(),
        "counted from the click: {approved}"
    );
    assert_eq!(
        result(&approved)["approval"]["retry_after_s"],
        0,
        "{approved}"
    );
    assert!(
        result(&approved)["approval"]["next_step"]
            .as_str()
            .is_some_and(|step| step.contains("post_import") && step.contains("now")),
        "an approved batch says to call again now: {approved}"
    );
    assert_eq!(intents(directory.path()), 0);
}

/// A batch posted by any other route releases whatever was held for it, so it
/// no longer keeps other batches waiting.
#[tokio::test]
async fn a_batch_posted_elsewhere_releases_its_hold() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    {
        let _lock = server.lock_import_admission().unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&line))
            .unwrap();
    }
    let _verified = server.call_tool("post_import", args).await;
    let _ = sent(simulator);
    assert!(!server.post_approvals.holds(&line.batch_id));
    assert!(!scripted.is_waiting(), "its dialog was closed");
}

/// Opens a held response when dropped, so that no read is left held however a
/// test's wait for the effect that releases it ends, a panic included.
struct OpenOnDrop<'a>(Option<&'a tally_protocol_simulator::DeliveryGate>);

impl Drop for OpenOnDrop<'_> {
    fn drop(&mut self) {
        if let Some(gate) = self.0 {
            gate.open();
        }
    }
}

/// Whether `batch_id`'s approval has lapsed for `reason`: the observable
/// effect a test waits on before it lets a held read go.
fn lapsed_for(approvals: &PostApprovals, batch_id: &str, reason: &str) -> bool {
    approvals
        .lapse_note(batch_id)
        .is_some_and(|note| note["reason"] == reason)
}

/// `post_import` over the stdio path every agent post takes, cancelled once
/// `simulator` has received `after` requests when that is given, and failed
/// if it has not ended within `bound`. A post that ends before that request
/// arrives is not waited for: nothing is left to cancel, and its answer goes
/// to the caller's assertions (#2093). One that has not ended within `bound`
/// fails saying where it stood.
///
/// When `held` is given, it is the gate of the response the cancel follows:
/// the response is let go only once the post has been withdrawn, so the cancel
/// lands while that read is held, by event and not by a delay (#2542). The gate
/// is opened however the wait ends, so that no read is left held.
async fn post_over_stdio(
    server: &Server,
    args: &Value,
    cancel: Option<(&SequenceSimulator, usize)>,
    held: Option<&tally_protocol_simulator::DeliveryGate>,
    bound: Duration,
) -> ToolCallEnd {
    // A held read is let go on the batch's withdrawal, so a post with no
    // batch to name fails here rather than waiting out its bound.
    let batch_id = args["batch_id"].as_str();
    assert!(
        held.is_none() || batch_id.is_some(),
        "a held post names its batch: {args}"
    );
    let withdrawn = || {
        batch_id.is_some_and(|batch_id| {
            lapsed_for(&server.post_approvals, batch_id, "request_cancelled")
        })
    };
    let started = std::time::Instant::now();
    let ended = std::cell::Cell::new(false);
    let (client, source) = tokio::io::duplex(1 << 16);
    let (_client_read, mut client_write) = tokio::io::split(client);
    let (source_read, mut source_write) = tokio::io::split(source);
    let mut reader = BufReader::new(source_read);
    let post = async {
        let end = SCRIPTED_APPROVAL
            .scope(ScriptedApproval::approving(), async {
                run_post(
                    server,
                    &json!(7),
                    args,
                    &mut reader,
                    &mut Framer::default(),
                    &mut std::collections::VecDeque::new(),
                    &mut source_write,
                )
                .await
            })
            .await;
        ended.set(true);
        end
    };
    let canceller = async {
        let _release = OpenOnDrop(held);
        if let Some((simulator, after)) = cancel {
            while simulator.received() <= after {
                if ended.get() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            client_write.write_all(CANCEL_7).await.unwrap();
            if held.is_some() {
                while !withdrawn() && !ended.get() {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
        }
    };
    let Ok((outcome, ())) =
        tokio::time::timeout(bound, async { tokio::join!(post, canceller) }).await
    else {
        panic!(
            "the post had not ended {:?} after it started (bound {bound:?}): the simulator had \
             received {:?} requests, and the cancel was to follow request {:?}; withdrawn: {}",
            started.elapsed(),
            cancel.map(|(simulator, _)| simulator.received()),
            cancel.map(|(_, after)| after),
            withdrawn(),
        );
    };
    outcome.unwrap()
}

/// How a post over stdio ended, for a failed assertion: its answer, cut short.
fn described(outcome: &ToolCallEnd) -> String {
    match outcome {
        ToolCallEnd::Answered(response) => format!(
            "answered: {}",
            response
                .value
                .to_string()
                .chars()
                .take(2_000)
                .collect::<String>()
        ),
        ToolCallEnd::Withdrawn { .. } => "withdrawn as cancelled".into(),
    }
}

/// The last three requests the simulator served, for a failed assertion: what
/// each was and how its answer went, so that a response cut short, a request
/// that was not the client's and a client that gave up are told apart (#2551).
fn last_served(observed: &[tally_protocol_simulator::ObservedRequest]) -> String {
    let from = observed.len().saturating_sub(3);
    observed[from..]
        .iter()
        .zip(from..)
        .map(|(request, index)| {
            format!(
                "[{index}: {} {}, body {} bytes sha256 {}, processed {}, cancelled {}, \
                 client stopped reading {}]",
                request.method,
                request.path,
                request.request_body_bytes,
                request.request_body_sha256.get(..12).unwrap_or_default(),
                request.request_processed,
                request.cancelled,
                request.client_stopped_reading_response,
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A post that ends before the request the cancel waits for is answered, not
/// waited on until its bound (#2093): here the cancel is to follow a request
/// the post never makes, and the post runs to its end.
#[tokio::test]
async fn a_post_that_ends_before_the_held_request_is_not_waited_for() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let never = usize::MAX - 1;
    let outcome = post_over_stdio(
        &server,
        &args,
        Some((&simulator, never)),
        None,
        Duration::from_secs(20),
    )
    .await;
    let _ = sent(simulator);
    assert!(
        matches!(outcome, ToolCallEnd::Answered(_)),
        "{}",
        described(&outcome)
    );
    assert_eq!(intents(directory.path()), 1, "it posted, uncancelled");
}

/// A post that has not ended within its bound fails saying where it stood:
/// how far into it the bound ran out, the requests the simulator had received
/// and the one the cancel was to follow (#2093). Its first read is answered
/// only after 300 milliseconds, so it cannot end within the 50 of its bound.
#[tokio::test]
#[should_panic(expected = "requests, and the cancel was to follow request Some(0)")]
async fn a_post_that_has_not_ended_within_its_bound_says_where_it_stood() {
    let mut plans = before_approval();
    plans[0] = plans[0]
        .clone()
        .with_delivery(Delivery::SlowHeaders(Duration::from_millis(300)));
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let _ = post_over_stdio(
        &server,
        &args,
        Some((&simulator, 0)),
        None,
        Duration::from_millis(50),
    )
    .await;
}

/// A cancellation that lands inside the queue's lease operation, through the
/// stdio path every agent post takes (#725, #778): the read in flight is
/// served in full, no later read of the operation is started, no intent is
/// written and no POST is sent, and the approval lapses as cancelled. Run with
/// each of the lease's reads before the POST held in turn. The control, the
/// same run never cancelled, posts: so the cancellation is what stopped it.
///
/// The order is set by events (#2542): the held read's response is not sent
/// until the simulator has received that request, the cancel has been sent
/// and the post has been withdrawn. The post is measured at no cost, so the
/// approval is posted in the call that answered it unless the reads before it
/// took more than the call's 45-second ceiling; with the measured cost, a runner
/// whose reads ran past about 24 seconds kept the approval for a later call,
/// and no lease was started.
///
/// A post that ends before the held request sends no cancel, so it fails as
/// that, with the requests the simulator served, and not as a cancellation
/// that did not take: on one Windows runner a read about twenty requests
/// before the approval appears to have failed (the answer's request and
/// response digests match a fault injected there), and the test said only
/// that the post was not withdrawn (#2551).
#[test]
fn a_cancel_inside_the_lease_finishes_the_held_read_and_starts_no_other() {
    let lease_reads = after_approval(xml(created_one())).len() - 1;
    async fn one_case(held_at: Option<usize>, bound: Duration) {
        let mut plans = before_approval();
        let lease_start = plans.len();
        let mut lease = after_approval(xml(created_one()));
        let post_at = lease_start + lease.len() - 1;
        let gate = tally_protocol_simulator::DeliveryGate::new();
        if let Some(held_at) = held_at {
            lease[held_at] = lease[held_at]
                .clone()
                .with_delivery(Delivery::Held(gate.clone()));
        }
        plans.extend(lease);
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let mut server = server_at(simulator.address(), directory.path());
        server.post_approvals = std::sync::Arc::new(PostApprovals::with_measured_post(
            directory.path(),
            Duration::ZERO,
        ));
        let (line, args) = saved_batch(&server);
        let outcome = post_over_stdio(
            &server,
            &args,
            held_at.map(|held_at| (&simulator, lease_start + held_at)),
            held_at.map(|_| &gate),
            bound,
        )
        .await;
        let observed = sent_after(simulator, &described(&outcome));
        if let Some(held_at) = held_at {
            // A post that ended before the held request was never cancelled:
            // that is a failed read, not a cancellation that did not take,
            // and the failure says which (#2551).
            let held = lease_start + held_at;
            assert!(
                observed.len() > held,
                "{held_at}: the post ended before it sent the held request {held}, so no cancel \
                 was sent; the simulator served {} requests, the last {}; the post {}",
                observed.len(),
                last_served(&observed),
                described(&outcome)
            );
            assert!(
                matches!(outcome, ToolCallEnd::Withdrawn { .. }),
                "{held_at}: answered as cancelled, but {}",
                described(&outcome)
            );
            assert_eq!(intents(directory.path()), 0, "{held_at}");
            assert_eq!(
                observed.len(),
                lease_start + held_at + 1,
                "{held_at}: the held read is the last request, and there is no POST"
            );
            assert!(
                observed.iter().all(|request| request.request_processed
                    && !request.cancelled
                    && !request.client_stopped_reading_response),
                "{held_at}: every started request was served in full, the held one too"
            );
            assert_eq!(
                server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
                "request_cancelled",
                "{held_at}"
            );
        } else {
            assert!(
                matches!(outcome, ToolCallEnd::Answered(_)),
                "the control: {}",
                described(&outcome)
            );
            assert_eq!(intents(directory.path()), 1, "the control posts");
            assert!(observed.len() > post_at);
        }
    }

    // Each case runs on a thread and a runtime of its own, as a separate
    // process would, with its own simulator (on its own port), directory,
    // server, approvals and bound: a case that is slow, or blocks its thread,
    // holds back no other (#2093). Every case is joined, and a panic in any of
    // them is passed on after the others have finished, with the case named.
    // A case whose thread is blocked, so that its own bound cannot fire, fails
    // by name once the cases have had their bound and a margin.
    const ONE_CASE: Duration = Duration::from_secs(60);
    const MARGIN: Duration = Duration::from_secs(30);
    let cases = (0..lease_reads).map(Some).chain([None]).collect::<Vec<_>>();
    let (finished, ends) = std::sync::mpsc::channel();
    let running = cases
        .iter()
        .map(|&held_at| {
            let finished = finished.clone();
            let case = std::thread::Builder::new()
                .name(format!("case {held_at:?}"))
                .spawn(move || {
                    // Sent however the case ends, a panic included.
                    struct Ended(Option<usize>, std::sync::mpsc::Sender<Option<usize>>);
                    impl Drop for Ended {
                        fn drop(&mut self) {
                            let _ = self.1.send(self.0);
                        }
                    }
                    let _ended = Ended(held_at, finished);
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap()
                        .block_on(Box::pin(one_case(held_at, ONE_CASE)));
                })
                .unwrap();
            (held_at, case)
        })
        .collect::<Vec<_>>();
    let started = std::time::Instant::now();
    let mut pending = cases.clone();
    while !pending.is_empty() {
        let left = (ONE_CASE + MARGIN).saturating_sub(started.elapsed());
        match ends.recv_timeout(left) {
            Ok(held_at) => pending.retain(|case| *case != held_at),
            Err(_) => panic!(
                "cases {pending:?} had not ended {:?} after they started: a case's thread is \
                 blocked, so its own bound could not fire",
                started.elapsed()
            ),
        }
    }
    let mut panicked = None;
    for (held_at, case) in running {
        if let Err(error) = case.join() {
            eprintln!("case {held_at:?} failed");
            panicked.get_or_insert(error);
        }
    }
    if let Some(error) = panicked {
        std::panic::resume_unwind(error);
    }
}

/// A post withdrawn inside the lease is answered as cancelled, and that
/// answer's receipt carries the trail of the sends that did run (#944): one
/// record per request the simulator served, in order, each answered, then the
/// one read the withdrawal refused.
/// Withdrawn with its input then closed (the post is finished on input's end)
/// and with its input left open (the post is finished on its own).
#[tokio::test]
async fn a_withdrawn_post_s_receipt_carries_the_trail_of_the_sends_that_ran() {
    for close_input in [true, false] {
        let mut plans = before_approval();
        let held = plans.len();
        let mut lease = after_approval(xml(created_one()));
        let gate = tally_protocol_simulator::DeliveryGate::new();
        lease[0] = lease[0].clone().with_delivery(Delivery::Held(gate.clone()));
        plans.extend(lease);
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let mut server = server_at(simulator.address(), directory.path());
        // Posted in the answering call however long its reads took (#2542).
        server.post_approvals = std::sync::Arc::new(PostApprovals::with_measured_post(
            directory.path(),
            Duration::ZERO,
        ));
        let (line, args) = saved_batch(&server);
        let approvals = std::sync::Arc::clone(&server.post_approvals);
        let (client, source) = tokio::io::duplex(1 << 16);
        let (client_read, mut client_write) = tokio::io::split(client);
        let (source_read, mut source_write) = tokio::io::split(source);
        let serve = SCRIPTED_APPROVAL.scope(
            ScriptedApproval::approving(),
            serve_stdio(server, BufReader::new(source_read), &mut source_write),
        );
        let client = async {
            let call = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
                "params": {"name": "post_import", "arguments": args}});
            let initialize = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18"}});
            client_write
                .write_all(format!("{initialize}\n{call}\n").as_bytes())
                .await
                .unwrap();
            // The held read goes only once the cancel has withdrawn the post:
            // ordered by events, not by a delay (#2542).
            let release = OpenOnDrop(Some(&gate));
            while simulator.received() <= held {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            client_write.write_all(CANCEL_7).await.unwrap();
            while !lapsed_for(&approvals, &line.batch_id, "request_cancelled") {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            drop(release);
            let mut lines = BufReader::new(client_read).lines();
            if !close_input {
                while let Some(line) = lines.next_line().await.unwrap() {
                    if serde_json::from_str::<Value>(&line).unwrap()["id"] == 7 {
                        break;
                    }
                }
            }
            client_write.shutdown().await.unwrap();
        };
        let (served, ()) = tokio::time::timeout(HANG_GUARD, async { tokio::join!(serve, client) })
            .await
            .unwrap();
        served.unwrap();
        let observed = sent(simulator);
        assert_eq!(
            observed.len(),
            held + 1,
            "{close_input}: the held read is the last"
        );
        let receipts =
            String::from_utf8(std::fs::read(directory.path().join("agent-egress.jsonl")).unwrap())
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .filter(|record| record["tool"] == "post_import")
                .collect::<Vec<_>>();
        assert_eq!(receipts.len(), 1, "{close_input}");
        let receipt = &receipts[0];
        assert_eq!(
            receipt["error"]["code"], "request_cancelled",
            "{close_input}"
        );
        // Each send, by the fields that name it: the requests the simulator
        // served, at their places and answered, then the next read of the
        // lease, refused by the withdrawal before it was sent (#778). Times and
        // response sizes vary, and the refused read's size is not observable.
        let mut expected = observed
            .iter()
            .enumerate()
            .map(|(index, request)| {
                let mut send = json!({"seq": index + 1, "outcome": "answered"});
                if request.method == "GET" {
                    send["kind"] = json!("status");
                } else {
                    send["kind"] = json!("post");
                    send["request_bytes"] = json!(request.request_body_bytes);
                }
                send
            })
            .collect::<Vec<_>>();
        expected.push(
            json!({"seq": observed.len() + 1, "outcome": "request_cancelled",
            "kind": "post"}),
        );
        let kept = expected.len().min(crate::request_trail::TRAIL_LAST);
        let trail = &receipt["request_trail"];
        assert_eq!(trail["sent"], expected.len(), "{close_input}");
        assert_eq!(trail["omitted"], expected.len() - kept, "{close_input}");
        assert_eq!(trail["failed"], 1, "{close_input}");
        assert_eq!(trail["last_failed_seq"], expected.len(), "{close_input}");
        let recorded = trail["last"]
            .as_array()
            .unwrap()
            .iter()
            .map(|send| {
                let mut named = json!({"seq": send["seq"], "outcome": send["outcome"],
                    "kind": send["kind"]});
                if send["outcome"] == "answered" {
                    if let Some(bytes) = send.get("request_bytes") {
                        named["request_bytes"] = bytes.clone();
                    }
                }
                named
            })
            .collect::<Vec<_>>();
        assert_eq!(recorded, expected[expected.len() - kept..], "{close_input}");
    }
}

/// An approval revoked by another route after this call took it, and before
/// the call spends it under the admission lock, refuses with its own code
/// (#791): nothing was recorded or sent, so the outcome is known and the
/// catch-all `import_dispatch_outcome_unknown` would misstate it. The held
/// catalogue read keeps the call between take and spend while the test
/// revokes.
#[tokio::test]
async fn an_approval_revoked_between_take_and_spend_is_refused_by_its_own_code() {
    let mut plans = before_approval();
    let lease_start = plans.len();
    let mut lease = after_approval(xml(created_one()));
    let held_at = 5;
    let gate = tally_protocol_simulator::DeliveryGate::new();
    lease[held_at] = xml(catalogue()).with_delivery(Delivery::Held(gate.clone()));
    let post_at = lease_start + lease.len() - 1;
    plans.extend(lease);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    // Taken in the answering call however long its reads took (#2542).
    server.post_approvals = std::sync::Arc::new(PostApprovals::with_measured_post(
        directory.path(),
        Duration::ZERO,
    ));
    let (line, args) = saved_batch(&server);
    let post = SCRIPTED_APPROVAL.scope(
        ScriptedApproval::approving(),
        server.call_tool("post_import", args),
    );
    let revoke = async {
        // The held read goes only once the revocation has lapsed the approval:
        // ordered by events, not by a delay (#2542).
        let release = OpenOnDrop(Some(&gate));
        tokio::time::timeout(HANG_GUARD, async {
            while simulator.received() <= lease_start + held_at {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .expect("the post reached the held read");
        assert_eq!(
            server.post_approvals.begin_redeem(&line.batch_id).err(),
            Some(ImportApprovalCode::InUse),
            "this call has taken the approval"
        );
        server
            .post_approvals
            .revoke(&line.batch_id, "revoked_elsewhere");
        assert!(
            lapsed_for(&server.post_approvals, &line.batch_id, "revoked_elsewhere"),
            "the revocation lapsed the taken approval"
        );
        drop(release);
    };
    let (refused, ()) = tokio::join!(post, revoke);
    let observed = sent(simulator);
    assert_eq!(
        result(&refused)["error"]["code"],
        "import_approval_revoked",
        "{refused}"
    );
    assert_eq!(
        refused["structuredContent"]["evidence"]["reason_code"],
        "import_approval_revoked"
    );
    assert_eq!(result(&refused)["attempt_recorded"], false, "{refused}");
    assert_eq!(intents(directory.path()), 0);
    assert_eq!(observed.len(), post_at, "every lease read, and no POST");
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "revoked_elsewhere"
    );
}

/// A refusal in the call redeeming an approval withdraws it: the next call
/// asks the person again rather than posting on the old click. Since slice
/// 2.0 the redeeming call is the first one after the click.
#[tokio::test]
async fn a_refused_redemption_withdraws_its_approval() {
    let mut plans = before_approval();
    plans.extend(before_approval_with_currencies(two_currencies()));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    let refused = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    assert_eq!(
        result(&refused)["error"]["code"],
        "import_multi_currency_unsupported",
        "{refused}"
    );
    assert!(!server.post_approvals.holds(&line.batch_id));
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );
    assert_eq!(intents(directory.path()), 0);
    // The redeeming call stops at the currency refusal: its last request is
    // the currency pair's closing company list (a POST), and the closing mode
    // probe its checks would otherwise end with (a GET /status, then the
    // company list) is never sent.
    assert_eq!(
        observed.len(),
        2 * before_approval().len() - probe().len() - numbering_read(&[]).len()
    );
    let last = observed.last().unwrap();
    assert_eq!(last.method, "POST", "the currency pair's closing read");
    let (first_call, redeeming) = observed.split_at(before_approval().len());
    // The first call's numbering read (bridge#724) comes after the mode probe
    // and is not reached by the redeeming call either.
    let first_call = &first_call[..first_call.len() - numbering_read(&[]).len()];
    let gets = |requests: &[tally_protocol_simulator::ObservedRequest]| {
        requests
            .iter()
            .filter(|request| request.method == "GET")
            .count()
    };
    assert_eq!(
        gets(redeeming) + 1,
        gets(first_call),
        "exactly the mode probe's GET /status is missing"
    );
}

/// A redemption that ends before its intent, here because another holder has
/// the endpoint's dispatch lease, is not left taken: the approval lapses, and
/// the batch is neither in use nor blocking another post.
#[tokio::test]
async fn a_redemption_ended_before_its_intent_is_not_left_taken() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let _other_holder = crate::endpoint_coordination::acquire(&server.settings.endpoint).unwrap();
    let refused = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    assert_eq!(
        result(&refused)["error"]["code"],
        "import_admission_busy",
        "{refused}"
    );
    assert_eq!(
        observed.len(),
        before_approval().len(),
        "nothing past the checks"
    );
    assert_eq!(intents(directory.path()), 0);
    assert!(!server.post_approvals.holds(&line.batch_id), "not stranded");
    assert!(matches!(
        server.post_approvals.begin(&line.batch_id),
        Begin::Ask(_)
    ));
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );
}

fn high_water_read() -> AgentReadRequest {
    AgentReadRequest::parse(
        crate::agent::read_profiles::render_agent_company_high_water(
            &bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("WR2 Unicode Lab")
                .unwrap(),
        ),
    )
    .unwrap()
}

fn cash_binding() -> bridge_tally_protocol::StandardLedgerCatalogBinding {
    crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue(),
        "WR2 Unicode Lab",
        GUID,
    )
    .unwrap()
    .bind_selected(["Cash".to_string()])
    .unwrap()
}

/// A dialog the test seam answers with approval, for `vouchers` vouchers.
async fn approved_dialog(vouchers: usize) -> PendingPostApproval {
    dialog_with(ScriptedApproval::approving(), vouchers).await
}

/// A dialog for `vouchers` vouchers, answered as `scripted` decides.
async fn dialog_with(scripted: ScriptedApproval, vouchers: usize) -> PendingPostApproval {
    SCRIPTED_APPROVAL
        .scope(scripted, async {
            PendingPostApproval::ask(
                "<ENVELOPE/>".into(),
                "Synthetic preview".into(),
                vec![bridge_tally_core::TallyDate::parse("20260901").unwrap(); vouchers],
                high_water_read(),
                high_water_read(),
                cash_binding(),
                None,
                high_water_read(),
                high_water_read(),
                None,
            )
        })
        .await
}

/// An approval the test seam grants for `vouchers` vouchers, with when it was
/// given and the native request for `line`.
async fn granted(
    line: &ImportLedgerLine,
    vouchers: usize,
) -> (ApprovedImport, Answered, NativePostRequest) {
    let (answer, answered) = approved_dialog(vouchers)
        .await
        .answer_within(Duration::from_secs(5))
        .await
        .ok()
        .expect("answered");
    let native = native_post_request(line, RemoteIds::from_ids(vec![Uuid::new_v4(); 1])).unwrap();
    (answer.expect("approved"), answered, native)
}

fn binding_of(line: &ImportLedgerLine, preview: &str) -> ApprovalBinding {
    let binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue(),
        "WR2 Unicode Lab",
        GUID,
    )
    .unwrap()
    .bind_selected(requested_ledger_names(&ImportPayload {
        company_guid: line.company_guid.clone(),
        vouchers: line.vouchers.clone(),
        amends_batch_id: None,
    }))
    .unwrap();
    ApprovalBinding::new(line, preview, &binding, PreviewForm::Listed)
}

fn held_line(directory: &std::path::Path) -> (Server, ImportLedgerLine) {
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory);
    let (line, _) = saved_batch(&server);
    (server, line)
}

type Change = fn(&mut ImportLedgerLine);

/// Redeemed only for what the person was shown: a different preview, voucher
/// count, batch digest, endpoint, company, or ledger binding is refused, and
/// the approval lapses with a note that is not an approval.
#[tokio::test]
async fn a_redemption_for_anything_else_is_refused_and_lapses() {
    let changes: [(&str, Change, usize, &str); 6] = [
        ("preview", |_| {}, 1, "Another preview"),
        ("count", |_| {}, 2, "Synthetic preview"),
        (
            "digest",
            |line| line.sha256 = "0".repeat(64),
            1,
            "Synthetic preview",
        ),
        (
            "endpoint",
            |line| line.endpoint_origin = Some("http://127.0.0.1:1".into()),
            1,
            "Synthetic preview",
        ),
        (
            "company",
            |line| {
                if let Some(company) = line.company.as_mut() {
                    company.company_number = "100999".into();
                }
            },
            1,
            "Synthetic preview",
        ),
        (
            "ledgers",
            |line| line.vouchers[0].entries[0].ledger = "Cash".into(),
            1,
            "Synthetic preview",
        ),
    ];
    for (case, change, vouchers, preview) in changes {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let approvals = PostApprovals::new(directory.path());
        let (request, answered, native) = granted(&line, vouchers).await;
        approvals
            .hold_approved(
                &line.batch_id,
                binding_of(&line, "Synthetic preview"),
                request,
                native,
                answered,
            )
            .unwrap();
        let mut fresh = line.clone();
        change(&mut fresh);
        assert_eq!(
            approvals
                .take_for_dispatch(&line.batch_id, &binding_of(&fresh, preview))
                .err(),
            Some(ImportApprovalCode::BindingChanged),
            "{case}"
        );
        let note = approvals.lapse_note(&line.batch_id).unwrap();
        assert_eq!(note["reason"], "approval_binding_changed", "{case}");
        assert_eq!(note["redeemable"], false, "{case}");
        assert!(
            matches!(approvals.begin(&line.batch_id), Begin::Ask(_)),
            "{case}"
        );
    }
}

/// Spent once, under the lock, before an intent: a second spend, a second
/// redemption (in use, not revoked), and a spend after a revocation are all
/// refused.
#[tokio::test]
async fn an_approval_is_spent_once_and_never_after_a_revocation() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    let (taken, _, _) = approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .unwrap();
    assert_eq!(
        approvals.take_for_dispatch(&line.batch_id, &binding).err(),
        Some(ImportApprovalCode::InUse)
    );
    approvals.spend(&line.batch_id, taken.id()).unwrap();
    assert_eq!(
        approvals.spend(&line.batch_id, taken.id()).err(),
        Some(UnderLockRefusal::ApprovalRevoked)
    );
    drop(taken);
    assert!(
        approvals.lapse_note(&line.batch_id).is_none(),
        "a spent approval leaves no note"
    );

    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    let (taken, _, _) = approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .unwrap();
    approvals.revoke(&line.batch_id, "request_cancelled");
    assert_eq!(
        approvals.spend(&line.batch_id, taken.id()).err(),
        Some(UnderLockRefusal::ApprovalRevoked)
    );
    assert_eq!(
        approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "request_cancelled"
    );
}

/// An approval not redeemed in time lapses, leaving a note, and the batch is
/// asked about afresh.
#[tokio::test]
async fn an_expired_approval_lapses_with_a_note() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::with_ttl(directory.path(), Duration::from_millis(1));
    let binding = binding_of(&line, "Synthetic preview");
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    std::thread::sleep(Duration::from_millis(5));
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Ask(_)));
    let note = approvals.lapse_note(&line.batch_id).unwrap();
    assert_eq!(note["reason"], "approval_expired");
    assert_eq!(note["state"], "approval_lapsed_unposted");

    // Redeemed late, one is refused as expired: the code the catalogue names.
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(
        approvals.take_for_dispatch(&line.batch_id, &binding).err(),
        Some(ImportApprovalCode::Expired)
    );
}

/// A process that ends holds nothing a new one can redeem: its approval
/// leaves only a note, which the next process reports and never posts from.
#[tokio::test]
async fn an_approval_does_not_survive_its_process() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(
            &line.batch_id,
            binding_of(&line, "Synthetic preview"),
            request,
            native,
            answered,
        )
        .unwrap();
    drop(approvals);
    let restarted = PostApprovals::new(directory.path());
    assert!(matches!(restarted.begin(&line.batch_id), Begin::Ask(_)));
    let note = restarted.lapse_note(&line.batch_id).unwrap();
    assert_eq!(note["reason"], "process_ended");
    assert_eq!(note["redeemable"], false);
    assert!(restarted
        .take_for_dispatch(&line.batch_id, &binding_of(&line, "Synthetic preview"))
        .is_err());
}

/// A dialog the person already answered, then revoked (a cancelled call):
/// the answer is dropped unread, whether the dialog was held or a joined call
/// had it out, and nothing is left to redeem.
#[tokio::test]
async fn an_answer_revoked_before_its_redemption_is_never_spent() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let native = || native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();

    // Held: answered while no call waits, then revoked.
    approvals
        .hold_pending(
            &line.batch_id,
            binding.clone(),
            approved_dialog(1).await,
            native(),
        )
        .unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    approvals.revoke(&line.batch_id, "request_cancelled");
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Ask(_)));
    assert!(approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .is_err());
    assert_eq!(
        approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "request_cancelled",
        "an approval given, then withdrawn, is noted"
    );

    // Joined: a call has the dialog out when the revocation lands.
    approvals
        .hold_pending(
            &line.batch_id,
            binding.clone(),
            approved_dialog(1).await,
            native(),
        )
        .unwrap();
    let Begin::Join(dialog) = approvals.begin(&line.batch_id) else {
        panic!("a held dialog is joined");
    };
    let answer = dialog
        .answer_within(Duration::from_secs(5))
        .await
        .ok()
        .expect("answered");
    approvals.revoke(&line.batch_id, "request_cancelled");
    assert!(matches!(
        approvals.settle_join(&line.batch_id, Ok(answer)),
        Joined::Refused(code) if code.as_str() == "import_approval_revoked"
    ));
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Ask(_)));
    assert!(approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .is_err());
}

/// Posted in the answering call only while the measured post still fits under
/// the ceiling (#725): at the boundary it does, a millisecond later it does not,
/// and a batch larger than any measured never does.
#[test]
fn an_approval_is_posted_in_its_call_only_while_the_measured_post_fits() {
    let directory = tempfile::tempdir().unwrap();
    let approvals = PostApprovals::new(directory.path());
    let dispatch_fits_in_call = |elapsed, vouchers| approvals.fits_in_call(elapsed, vouchers);
    let boundary = CALL_CEILING - MEASURED_POST;
    assert_eq!(boundary, Duration::from_millis(24_050));
    assert!(dispatch_fits_in_call(Duration::ZERO, 1));
    assert!(dispatch_fits_in_call(boundary, 50));
    assert!(!dispatch_fits_in_call(
        boundary + Duration::from_millis(1),
        50
    ));
    assert!(dispatch_fits_in_call(Duration::ZERO, 200));
    assert!(!dispatch_fits_in_call(Duration::ZERO, 201));
    assert!(!dispatch_fits_in_call(Duration::MAX, 1));
}

/// A joining call that finds a click already made posts it only while the measured
/// redeem, which re-runs every check before posting, still fits under the
/// ceiling (#725 slice 2.0): at the boundary it does, a millisecond later it
/// does not, and a batch larger than the one redeem measured live never does.
#[test]
fn a_joined_approval_is_posted_in_its_call_only_while_the_measured_redeem_fits() {
    let directory = tempfile::tempdir().unwrap();
    let approvals = PostApprovals::new(directory.path());
    let redeem_fits_in_call = |elapsed, vouchers| approvals.redeem_fits_in_call(elapsed, vouchers);
    let boundary = CALL_CEILING - MEASURED_REDEEM;
    assert_eq!(MEASURED_REDEEM, Duration::from_millis(18_090));
    assert_eq!(MEASURED_REDEEM_VOUCHERS, 50);
    assert_eq!(boundary, Duration::from_millis(26_910));
    assert!(redeem_fits_in_call(Duration::ZERO, 1));
    assert!(redeem_fits_in_call(boundary, 50));
    assert!(!redeem_fits_in_call(
        boundary + Duration::from_millis(1),
        50
    ));
    assert!(!redeem_fits_in_call(Duration::ZERO, 51));
    assert!(!redeem_fits_in_call(Duration::MAX, 1));
}

/// The single-voucher dialog shows each narration exactly as the post sends
/// it (#1055 point 5): without leading or trailing spaces, as one whole value.
/// An absent narration stays `(none)`, and one made only of spaces is posted
/// empty and shown as `""`. A batch's voucher lines show it the same way.
#[test]
fn the_dialog_shows_each_narration_exactly_as_the_post_sends_it() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let (one, _) = saved_batch(&server);
    let endpoint = server.settings.endpoint.clone();
    let narration_line = |line: &ImportLedgerLine| {
        agent_review_preview(line, &endpoint)
            .unwrap()
            .lines()
            .find(|text| text.starts_with("Narration: "))
            .expect("a single voucher's dialog shows its narration")
            .to_owned()
    };
    let posted = |line: &ImportLedgerLine| {
        let xml = super::super::render_native_vouchers_xml(
            &crate::synthetic_company_name("Synthetic company"),
            line.vouchers.iter().map(|voucher| (voucher, Uuid::nil())),
        );
        let start = xml.find("<NARRATION>").expect("a narration element") + "<NARRATION>".len();
        let end = xml[start..].find("</NARRATION>").unwrap() + start;
        xml[start..end].to_owned()
    };
    for (saved, shown, sent) in [
        (
            Some("  Rent for June  "),
            "Narration: \"Rent for June\"",
            "Rent for June",
        ),
        (
            Some("Rent for June"),
            "Narration: \"Rent for June\"",
            "Rent for June",
        ),
        (Some("   "), "Narration: \"\"", ""),
        (None, "Narration: (none)", ""),
    ] {
        let mut line = one.clone();
        line.vouchers[0].narration = saved.map(str::to_owned);
        assert_eq!(narration_line(&line), shown, "{saved:?}");
        assert_eq!(posted(&line), sent, "{saved:?}");
    }
    let mut two = one.clone();
    let mut second = two.vouchers[0].clone();
    second.bridge_txn_id = "journal-583-2".into();
    second.narration = Some("  Second rent  ".into());
    two.vouchers.push(second);
    let batch = agent_review_preview(&two, &endpoint).unwrap();
    for shown in [
        "Journal 1-Sep-2026  12.5  Dr \"WR2 Sales\"  Cr \"Cash\"  \"Synthetic test only\"",
        "Journal 1-Sep-2026  12.5  Dr \"WR2 Sales\"  Cr \"Cash\"  \"Second rent\"",
    ] {
        assert!(batch.lines().any(|text| text == shown), "{shown}\n{batch}");
    }
    // Outer spaces no longer count against the dialog's 100-character line
    // cap: an 87-character narration fills its line exactly, and two spaces
    // each side would have put it at 104. The build's eligibility and the
    // post read this same preview.
    let text = "R".repeat(87);
    let mut padded = one.clone();
    padded.vouchers[0].narration = Some(format!("  {text}  "));
    let preview = review_preview_for(&padded, &endpoint, PostScope::Vouchers).unwrap();
    let shown = format!("Narration: \"{text}\"");
    assert_eq!(shown.chars().count(), 100);
    assert!(preview.lines().any(|line| line == shown), "{preview}");
}

/// The agent's dialog says when its post happens, in both preview shapes and
/// inside the dialog's caps; the desktop's preview does not carry it.
#[test]
fn the_agent_preview_says_when_the_post_happens() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let (one, _) = saved_batch(&server);
    let endpoint = server.settings.endpoint.clone();
    let [now] = agent_post_timing_lines();
    assert_eq!(
        now,
        "ComplyEaze Bridge posts now or if asked again within 15 min, unless cancelled, refused or restarted."
    );
    // Exactly at the width cap, which refuses only past it: no margin.
    assert_eq!(now.chars().count(), BATCH_REVIEW_MAX_LINE_CHARS, "{now}");
    let single = agent_review_preview(&one, &endpoint).unwrap();
    // The last line ComplyEaze Bridge writes: only the voucher's own text,
    // under its heading, follows it.
    assert!(
        single.contains(&format!("\n{now}\n{VOUCHER_TEXT_HEADING}\nReference: ")),
        "{single}"
    );
    assert!(!admit_fresh_saved_voucher(&one, &endpoint)
        .unwrap()
        .contains(&now));
    let mut two = one.clone();
    let mut second = two.vouchers[0].clone();
    second.bridge_txn_id = "journal-583-2".into();
    second
        .entries
        .iter_mut()
        .for_each(|entry| entry.amount = ImportAmount::parse("7.25").unwrap());
    two.vouchers.push(second);
    let batch = agent_review_preview(&two, &endpoint).unwrap();
    assert!(batch.ends_with(&format!("\n{now}")), "{batch}");
    // The product is named in full in every line the person reads, in a
    // single voucher's dialog and in a batch's.
    for text in [&single, &batch] {
        assert!(
            text.contains("ComplyEaze Bridge"),
            "the product is not named at all: {text}"
        );
        for (at, _) in text.match_indices("Bridge") {
            assert!(
                text[..at].ends_with("ComplyEaze "),
                "a bare Bridge at {at}: {text}"
            );
        }
        // A native post adds no marker to the narration (#864), so the
        // dialog must not claim one. Every line about narrations, apart from
        // the narration shown as a value, is one of these whole sentences, so
        // any added claim about them fails here, whatever its wording.
        assert!(text.contains(
            "Ledgers checked by identity against the build; narrations sent as prepared, nothing added."
        ));
        assert!(!text.contains("batch reference"), "{text}");
        for line in text.lines() {
            if line.to_lowercase().contains("narration") && !line.starts_with("Narration: ") {
                assert!(
                    [
                        "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
                        "Each voucher: type, date, amount, ledger, narration (references not shown):",
                        "Each line ends with its narration, quoted; a cut one is marked … (+N characters).",
                    ]
                    .contains(&line),
                    "an unexpected line about narrations: {line:?}"
                );
            }
        }
        assert!(text.contains(
            "Pause other edits/imports; keep this company and Tally mode as is until ComplyEaze Bridge finishes."
        ));
    }
    // The footer counts inside the caps: one long enough is refused.
    let crowded = vec!["x".to_string(); BATCH_REVIEW_MAX_LINES];
    for line in [&one, &two] {
        assert_eq!(
            review_preview_with(line, &endpoint, &crowded).err(),
            Some(FailureCode::from(ImportPostCode::ReviewTooLarge))
        );
    }
}

/// One Journal with `entries` lines: `entries - 1` debits and one credit.
fn journal_of(saved: &ImportLedgerLine, entries: usize) -> ImportLedgerLine {
    let mut line = saved.clone();
    let debit = line.vouchers[0].entries[0].clone();
    let mut credit = line.vouchers[0].entries[1].clone();
    let mut lines = Vec::new();
    for _ in 0..entries - 1 {
        let mut entry = debit.clone();
        entry.amount = ImportAmount::parse("1.00").unwrap();
        lines.push(entry);
    }
    credit.amount = ImportAmount::parse(&(format!("{}.00", entries - 1))).unwrap();
    lines.push(credit);
    line.vouchers[0].entries = lines;
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("WR2 Unicode Lab"),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
    line
}

/// The build's eligibility and the post decide "fits the dialog" with the one
/// function, on the preview the post will show: a Journal the desktop's
/// preview fits but the agent's, with its timing lines, does not, is refused
/// as the post would refuse it, at the line where the two part.
#[test]
fn build_and_post_agree_on_what_fits_the_dialog() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let endpoint = server.settings.endpoint.clone();
    let (saved, _) = saved_batch(&server);
    let seven = journal_of(&saved, 7);
    let eight = journal_of(&saved, 8);
    assert_eq!(
        review_preview_for(&seven, &endpoint, PostScope::Vouchers)
            .unwrap()
            .lines()
            .count(),
        24
    );
    assert!(review_preview_for(&eight, &endpoint, PostScope::JournalOnly).is_ok());
    for refused in [
        review_preview_for(&eight, &endpoint, PostScope::Vouchers).err(),
        admit_saved_voucher(&eight, &endpoint, PostScope::Vouchers, 1).err(),
    ] {
        assert_eq!(
            refused,
            Some(FailureCode::from(ImportPostCode::ReviewTooLarge))
        );
    }
    assert!(admit_saved_voucher(&seven, &endpoint, PostScope::Vouchers, 1).is_ok());
}

/// An approval answered for a call already withdrawn is not kept for the next
/// call: the refusal under the lock, on its own, apart from the biased wait.
#[tokio::test]
async fn an_approval_is_not_held_for_a_withdrawn_call() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let (request, answered, native) = granted(&line, 1).await;
    let withdrawn = tokio_util::sync::CancellationToken::new();
    withdrawn.cancel();
    let held = crate::tally::runtime::TOOL_CANCELLATION
        .scope(withdrawn, async {
            approvals.hold_approved(&line.batch_id, binding, request, native, answered)
        })
        .await;
    assert_eq!(
        held.err(),
        Some(FailureCode::from(ToolRequestCode::RequestCancelled))
    );
    assert!(!approvals.holds(&line.batch_id));
}

/// A call re-entered to redeem that finds nothing to redeem (revoked between
/// its Join and the re-entry) is refused, asks nobody and sends nothing (#725
/// slice 2.0). It can never fall back to asking, which would show the person a
/// second dialog for one batch: the scripted seam here would approve one.
#[tokio::test]
async fn a_redeem_only_entry_with_nothing_held_is_refused_and_asks_nobody() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let refused = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.post_import_entry(
                &args,
                None,
                PostScope::Vouchers,
                Entry::RedeemOnly {
                    evidence: evidence_from_runtime_read(
                        crate::tally::runtime::RuntimeReadEvidence::empty(),
                    ),
                    call_started: std::time::Instant::now(),
                },
            ),
        )
        .await
        .unwrap();
    let Pass::Done(refused) = refused else {
        panic!("a redeem-only pass never hands on another redeem");
    };
    let observed = sent(simulator);
    assert_eq!(
        refused.payload["result"]["error"]["code"], "import_approval_revoked",
        "{}",
        refused.payload
    );
    assert!(scripted.counts().is_empty(), "no dialog was asked");
    assert!(observed.is_empty(), "nothing was sent to Tally");
    assert_eq!(intents(directory.path()), 0);
    assert!(!server.post_approvals.holds(&line.batch_id));
}

/// A re-entered call goes on only for this batch's approval, in its time: an
/// empty slot, an open dialog, another batch's approval, one taken by another
/// call and one past its time are each refused (#725 slice 2.0).
#[tokio::test]
async fn a_redeem_only_begin_goes_on_only_for_this_batchs_live_approval() {
    const OTHER: &str = "bridge-00000000-0000-4000-8000-000000000586";
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let approvals = PostApprovals::new(directory.path());
    let refusal = |approvals: &PostApprovals| approvals.begin_redeem(&line.batch_id).err();

    assert_eq!(
        refusal(&approvals),
        Some(ImportApprovalCode::Revoked),
        "nothing held"
    );

    let (_, _, native) = granted(&line, 1).await;
    approvals
        .hold_pending(
            &line.batch_id,
            binding.clone(),
            dialog_with(ScriptedApproval::held(), 1).await,
            native,
        )
        .unwrap();
    assert_eq!(
        refusal(&approvals),
        Some(ImportApprovalCode::Revoked),
        "a dialog still open is joined, never redeemed"
    );
    approvals.revoke(&line.batch_id, "test_reset");

    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(OTHER, binding.clone(), request, native, answered)
        .unwrap();
    assert_eq!(
        refusal(&approvals),
        Some(ImportApprovalCode::Revoked),
        "another batch's approval"
    );
    approvals.revoke(OTHER, "test_reset");

    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    assert_eq!(
        approvals.begin_redeem(&line.batch_id),
        Ok(PreviewForm::Listed)
    );
    let (taken, _, _) = approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .unwrap();
    assert_eq!(
        refusal(&approvals),
        Some(ImportApprovalCode::InUse),
        "taken by another call"
    );
    drop(taken);

    let expiring = PostApprovals::with_ttl(directory.path(), Duration::from_millis(1));
    let (request, answered, native) = granted(&line, 1).await;
    expiring
        .hold_approved(&line.batch_id, binding, request, native, answered)
        .unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(
        expiring.begin_redeem(&line.batch_id).err(),
        Some(ImportApprovalCode::Expired)
    );
}

/// A batch dispatched by another route while a joining call waits is not
/// posted when the person then approves: that call only reports the approval,
/// and the next reloads the batch, finds it dispatched, withdraws the approval
/// and only reconciles (#725 slice 2.0). The note's reason tells the two
/// apart: a post refused under the lock would lapse it as refused.
#[tokio::test]
async fn a_batch_dispatched_while_its_approval_waits_is_reconciled_not_posted() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    first_call_pending(&server, directory.path(), &line, &args, &scripted).await;

    let elsewhere_then_click = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while !server.post_approvals.joined_for_test(&line.batch_id) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("the second call joined the held dialog");
        {
            let _lock = server.lock_import_admission().unwrap();
            server
                .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&line))
                .unwrap();
        }
        scripted.answer(true);
    };
    let (approved, ()) = tokio::join!(
        server.call_tool("post_import", args.clone()),
        elsewhere_then_click
    );
    assert_eq!(
        result(&approved)["approval"]["state"],
        "approved",
        "{approved}"
    );
    let reconciled = server.call_tool("post_import", args).await;
    let _ = sent(simulator);
    assert_eq!(
        intents(directory.path()),
        1,
        "only the other route's intent: {reconciled}"
    );
    assert!(!server.post_approvals.holds(&line.batch_id));
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "batch_already_dispatched",
        "{reconciled}"
    );
    assert_eq!(scripted.counts(), [1]);
}

/// What happens between a call's two passes, run by the test seam there.
type Between = std::sync::Arc<dyn Fn() + Send + Sync>;

/// A click made while no call waited, then a call run with `between` between
/// its passes. The simulator serves further reads, so a second pass that
/// tried to ask the person again reaches Tally and is seen, by its dialog or
/// by the refusal it ends in (an Entry::Fresh second pass ended in a mode
/// probe refusal when measured, 28 Sep 2026).
async fn two_pass_call_with(
    between: impl FnOnce(&Server, &ImportLedgerLine) -> Between,
) -> (
    Value,
    ImportLedgerLine,
    tempfile::TempDir,
    Server,
    ScriptedApproval,
) {
    two_pass_call_recording(between, Default::default()).await
}

/// `two_pass_call_with`, noting the start each pass took its budgets from.
async fn two_pass_call_recording(
    between: impl FnOnce(&Server, &ImportLedgerLine) -> Between,
    starts: std::sync::Arc<std::sync::Mutex<Vec<std::time::Instant>>>,
) -> (
    Value,
    ImportLedgerLine,
    tempfile::TempDir,
    Server,
    ScriptedApproval,
) {
    let (plans, _) = pending_then_posted_plans();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    first_call_pending(&server, directory.path(), &line, &args, &scripted).await;
    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    let hook = between(&server, &line);
    let answer = CALL_STARTS
        .scope(
            starts,
            BETWEEN_PASSES.scope(
                hook,
                SCRIPTED_APPROVAL.scope(scripted.clone(), server.call_tool("post_import", args)),
            ),
        )
        .await;
    let _ = sent(simulator);
    (answer, line, directory, server, scripted)
}

/// Both passes of a call, and the marks readback that spends the budget, take
/// it from the call's start, not their own (V4 P3(1) on #889): the redeem-only
/// pass is entered later, and a start taken afresh there would hand it a full
/// ceiling it no longer has.
#[tokio::test]
async fn both_passes_of_a_call_take_their_budgets_from_the_calls_start() {
    let starts: std::sync::Arc<std::sync::Mutex<Vec<std::time::Instant>>> = Default::default();
    let (answer, ..) = two_pass_call_recording(
        |_, _| std::sync::Arc::new(|| std::thread::sleep(Duration::from_millis(25))),
        std::sync::Arc::clone(&starts),
    )
    .await;
    let starts = starts.lock().unwrap().clone();
    assert_eq!(
        starts.len(),
        3,
        "each pass's entry, then the marks readback that reads the budget: {answer}"
    );
    assert!(
        starts.iter().all(|start| *start == starts[0]),
        "a pass or the readback restarted the clock: {starts:?}"
    );
}

/// An approval lost between the passes (here withdrawn, as an expiry landing
/// there would lapse it) is refused by the second pass, which never asks the
/// person again (#725 slice 2.0): one dialog in all, and no intent.
#[tokio::test]
async fn an_approval_lost_between_the_passes_is_refused_and_asks_nobody_again() {
    let (answer, line, directory, server, scripted) = two_pass_call_with(|server, line| {
        let approvals = std::sync::Arc::clone(&server.post_approvals);
        let batch_id = line.batch_id.clone();
        std::sync::Arc::new(move || approvals.revoke(&batch_id, "approval_expired"))
    })
    .await;
    assert_eq!(
        result(&answer)["error"]["code"],
        "import_approval_revoked",
        "{answer}"
    );
    assert_eq!(scripted.counts(), [1], "no second dialog: {answer}");
    assert_eq!(intents(directory.path()), 0);
    assert!(!server.post_approvals.holds(&line.batch_id));
}

/// A post of the batch by another route landing between the passes (another
/// process's intent in the shared journal) is reconciled by the second pass,
/// never posted again (#725 slice 2.0).
#[tokio::test]
async fn a_post_elsewhere_between_the_passes_is_reconciled_not_posted() {
    let (answer, line, directory, server, scripted) = two_pass_call_with(|server, line| {
        let other = server_at("127.0.0.1:9".parse().unwrap(), &server.settings.data_dir);
        let line = line.clone();
        std::sync::Arc::new(move || {
            let _lock = other.lock_import_admission().unwrap();
            other
                .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&line))
                .unwrap();
        })
    })
    .await;
    assert_eq!(
        intents(directory.path()),
        1,
        "only the other route's intent: {answer}"
    );
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "batch_already_dispatched",
        "{answer}"
    );
    assert_eq!(scripted.counts(), [1]);
}

/// A cancellation landing between the passes, as `withdraw_post` makes one
/// (the call's token cancelled, then its approval revoked), posts nothing and
/// asks nobody again (#725 slice 2.0).
#[tokio::test]
async fn a_cancel_between_the_passes_posts_nothing() {
    let token = tokio_util::sync::CancellationToken::new();
    let cancel = token.clone();
    let (answer, line, directory, server, scripted) = crate::tally::runtime::TOOL_CANCELLATION
        .scope(
            token,
            two_pass_call_with(move |server, line| {
                let approvals = std::sync::Arc::clone(&server.post_approvals);
                let batch_id = line.batch_id.clone();
                std::sync::Arc::new(move || {
                    cancel.cancel();
                    approvals.revoke(&batch_id, "request_cancelled");
                })
            }),
        )
        .await;
    assert_eq!(intents(directory.path()), 0, "{answer}");
    assert_eq!(scripted.counts(), [1], "no second dialog: {answer}");
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "request_cancelled"
    );
}

/// A redeem-only pass of the desktop's Journal post, a pair the flow never
/// builds but the types allow, is refused before anything could ask the
/// person: the desktop asks through its own dialog, so no redeem-only pass of
/// any scope shows a second one (#725 slice 2.0).
#[tokio::test]
async fn a_redeem_only_pass_of_the_desktop_post_is_refused_and_asks_nobody() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let refused = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.post_import_entry(
                &args,
                None,
                PostScope::JournalOnly,
                Entry::RedeemOnly {
                    evidence: evidence_from_runtime_read(
                        crate::tally::runtime::RuntimeReadEvidence::empty(),
                    ),
                    call_started: std::time::Instant::now(),
                },
            ),
        )
        .await
        .unwrap();
    let Pass::Done(refused) = refused else {
        panic!("a redeem-only pass never hands on another redeem");
    };
    let observed = sent(simulator);
    assert_eq!(
        refused.payload["result"]["error"]["code"], "import_approval_revoked",
        "{}",
        refused.payload
    );
    assert!(scripted.counts().is_empty(), "no dialog was asked");
    assert!(observed.is_empty(), "nothing was sent to Tally");
    assert_eq!(intents(directory.path()), 0);
}

/// The wire-wait policy of `two_pass_call_with_the_wire_taken_between`: how
/// long a pass with time left waits for the endpoint's wire lock. The two tests
/// below stand on either side of it.
const WIRE_WAIT_POLICY: std::time::Duration = std::time::Duration::from_secs(2);

/// A whole post call whose Join finds the person's click and hands on a
/// redeem-only pass (#725 slice 2.0), with another holder taking the
/// endpoint's wire lock between the passes and a 2 s wire-wait policy (#893).
/// `elapsed`, when given, is how far into the call the redeem pass takes
/// itself to start. Returns the answer, the budget the pass ran on, how long
/// the call took from the click, the batch line, the server and its data
/// directory, which holds the approval's lapse note.
async fn two_pass_call_with_the_wire_taken_between(
    elapsed: Option<std::time::Duration>,
) -> (
    Value,
    std::time::Duration,
    std::time::Duration,
    ImportLedgerLine,
    Server,
    tempfile::TempDir,
) {
    use crate::endpoint_wire::FileWireGate;
    use bridge_tally_transport::{TallyWireGate, WireRetryPolicy};
    use std::time::{Duration, Instant};
    let (plans, _) = pending_then_posted_plans();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    let wire = crate::tally::TallyRuntime::default()
        .wire_gate_config()
        .clone()
        .with_retry(WireRetryPolicy::new(Duration::from_millis(50), WIRE_WAIT_POLICY).unwrap());
    server.runtime = crate::tally::TallyRuntime::default().with_wire_gate_config(wire.clone());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    first_call_pending(&server, directory.path(), &line, &args, &scripted).await;
    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    let taken = std::sync::Arc::new(std::sync::Mutex::new(None));
    let hook: Between = {
        let taken = std::sync::Arc::clone(&taken);
        let gate = FileWireGate::new(wire.root().clone(), server.settings.endpoint.clone());
        std::sync::Arc::new(move || {
            *taken.lock().unwrap() = Some(gate.try_acquire().unwrap());
        })
    };
    let budgets = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let call = REDEEM_WIRE_BUDGETS.scope(
        std::sync::Arc::clone(&budgets),
        BETWEEN_PASSES.scope(
            hook,
            SCRIPTED_APPROVAL.scope(scripted.clone(), server.call_tool("post_import", args)),
        ),
    );
    let started = Instant::now();
    let answer = match elapsed {
        Some(elapsed) => REDEEM_PASS_ELAPSED.scope(elapsed, call).await,
        None => call.await,
    };
    let took = started.elapsed();
    drop(taken.lock().unwrap().take());
    let _ = sent(simulator);
    let budget = *budgets
        .lock()
        .unwrap()
        .first()
        .expect("the call reached its redeem-only pass");
    (answer, budget, took, line, server, directory)
}

/// What a busy refusal of a redeem-only pass leaves: nothing recorded or sent,
/// and the person's approval lapsed with a note that is not an approval, so
/// the next call asks again (#893; the busy-lapse question is #869).
fn assert_refused_busy_and_lapsed(answer: &Value, line: &ImportLedgerLine, server: &Server) {
    let result = &answer["structuredContent"]["result"];
    assert_eq!(result["error"]["code"], "tally_endpoint_busy", "{answer}");
    assert_eq!(result["attempt_recorded"], false, "{answer}");
    assert!(!server.post_approvals.holds(&line.batch_id), "{answer}");
    let note = server
        .post_approvals
        .lapse_note(&line.batch_id)
        .expect("the approval lapsed with a note");
    assert_eq!(note["reason"], "post_refused_before_intent", "{note}");
    assert_eq!(note["redeemable"], false, "{note}");
}

/// A redeem-only pass that starts with no time left under the call's ceiling
/// waits for nothing (#893): its first admission read meets the held lock and
/// is refused at once as `tally_endpoint_busy`, before the attempt is recorded,
/// rather than waiting on what the call's shared budget still holds. That it
/// waited for nothing is the zero budget it ran on. The time is checked only
/// against the policy itself: a pass that waited would take at least that
/// long, as the control below does, so the bound is not a guess at how fast a
/// loaded machine runs the rest of the call.
#[tokio::test]
async fn a_redeem_pass_with_no_time_left_is_refused_busy_at_once() {
    let (answer, budget, took, line, server, directory) =
        two_pass_call_with_the_wire_taken_between(Some(std::time::Duration::from_secs(40))).await;
    assert_eq!(budget, std::time::Duration::ZERO, "{answer}");
    assert!(
        took < WIRE_WAIT_POLICY,
        "the policy budget was not waited: {took:?}"
    );
    assert_refused_busy_and_lapsed(&answer, &line, &server);
    assert_eq!(intents(directory.path()), 0, "{answer}");
}

/// The control: a redeem-only pass with time left waits on what the call's
/// shared budget has left, here the whole 2 s policy, before the same refusal.
#[tokio::test]
async fn a_redeem_pass_with_time_left_waits_the_shared_budget() {
    let (answer, budget, took, line, server, directory) =
        two_pass_call_with_the_wire_taken_between(None).await;
    assert_eq!(budget, WIRE_WAIT_POLICY, "{answer}");
    assert!(
        took >= WIRE_WAIT_POLICY,
        "the pass waited its budget: {took:?}"
    );
    assert_refused_busy_and_lapsed(&answer, &line, &server);
    assert_eq!(intents(directory.path()), 0, "{answer}");
}

/// A person's click that landed while no call waited (#857): the dialog is still
/// in the slot with its answer, and the batch is saved and journaled.
struct Clicked {
    server: Server,
    line: ImportLedgerLine,
    args: Value,
    simulator: SequenceSimulator,
    directory: tempfile::TempDir,
}

async fn clicked_while_no_call_waits() -> Clicked {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::held();
    first_call_pending(&server, directory.path(), &line, &args, &scripted).await;
    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    Clicked {
        server,
        line,
        args,
        simulator,
        directory,
    }
}

/// The call was refused with `code` before its checked body, and the click it
/// found did not keep the slot: it lapsed with a note, another batch is asked,
/// and nothing went to Tally past the first call's checks or into the journal.
fn assert_refused_and_slot_freed(clicked: Clicked, refused: &Value, code: &str) {
    assert_eq!(result(refused)["error"]["code"], code, "{refused}");
    let approvals = &clicked.server.post_approvals;
    assert!(!approvals.holds(&clicked.line.batch_id), "not stranded");
    assert!(
        matches!(approvals.begin(OTHER), Begin::Ask(_)),
        "another batch is asked, not refused as busy"
    );
    assert_eq!(
        approvals.lapse_note(&clicked.line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );
    assert_eq!(intents(clicked.directory.path()), 0);
    assert_eq!(sent(clicked.simulator).len(), before_approval().len());
}

/// A refusal before the body used to leave a clicked approval held for its whole
/// limit, refusing every other batch as `post_approval_busy` (#857).
#[tokio::test]
async fn a_busy_journal_before_the_checks_does_not_strand_a_click() {
    let clicked = clicked_while_no_call_waits().await;
    let held = clicked.server.lock_import_admission().unwrap();
    let refused = clicked
        .server
        .call_tool("post_import", clicked.args.clone())
        .await;
    drop(held);
    assert_refused_and_slot_freed(clicked, &refused, "import_admission_busy");
}

#[tokio::test]
async fn a_missing_batch_does_not_strand_a_click() {
    let clicked = clicked_while_no_call_waits().await;
    std::fs::write(
        clicked.directory.path().join("agent-import-ledger.jsonl"),
        b"",
    )
    .unwrap();
    let refused = clicked
        .server
        .call_tool("post_import", clicked.args.clone())
        .await;
    assert_refused_and_slot_freed(clicked, &refused, "import_batch_not_found");
}

#[tokio::test]
async fn a_wrong_company_does_not_strand_a_click() {
    let clicked = clicked_while_no_call_waits().await;
    let mut args = clicked.args.clone();
    args["company_guid"] = json!(OTHER_COMPANY_GUID);
    let refused = clicked.server.call_tool("post_import", args).await;
    assert_refused_and_slot_freed(clicked, &refused, "import_batch_company_mismatch");
}

/// A refusal inside the checked body, but before `begin()` (here the saved file
/// no longer matches its record), withdraws a click the same way (#857): the
/// widened `revoke_unredeemed` reaches it too.
#[tokio::test]
async fn a_changed_file_before_the_approval_step_does_not_strand_a_click() {
    let clicked = clicked_while_no_call_waits().await;
    std::fs::write(
        clicked
            .server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", clicked.line.batch_id)),
        b"<ENVELOPE/>",
    )
    .unwrap();
    let refused = clicked
        .server
        .call_tool("post_import", clicked.args.clone())
        .await;
    assert_refused_and_slot_freed(clicked, &refused, "import_batch_changed");
}

const OTHER_COMPANY_GUID: &str = "00000000-0000-4000-8000-0000000000aa";

/// The desktop's journal-only post holds no agent approval: its early refusal
/// leaves the click alone.
#[tokio::test]
async fn a_journal_only_refusal_leaves_an_agent_click_held() {
    let clicked = clicked_while_no_call_waits().await;
    let refused = clicked
        .server
        .post_import_checked(&clicked.args, Some(&"0".repeat(64)), PostScope::JournalOnly)
        .await
        .err()
        .expect("a stale digest is refused");
    assert_eq!(refused.code, "import_batch_changed");
    assert!(
        clicked
            .server
            .post_approvals
            .answered_for_test(&clicked.line.batch_id),
        "the click stays held for its own batch's next call"
    );
    assert!(clicked
        .server
        .post_approvals
        .lapse_note(&clicked.line.batch_id)
        .is_none());
    clicked.simulator.cancel();
}

/// Only an approval that was given and not taken is withdrawn: a clicked dialog
/// and a collected approval, of this batch. An open or declined dialog, one a
/// call waits on, a taken approval and another batch's hold stay.
#[tokio::test]
async fn revoke_unredeemed_takes_only_a_given_untaken_approval_of_its_batch() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let native = || native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();

    // A dialog the person approved while no call waited: withdrawn, with a note.
    let approvals = PostApprovals::new(directory.path());
    let dialog = dialog_with(ScriptedApproval::approving(), 1).await;
    approvals
        .hold_pending(
            &line.batch_id,
            binding_of(&line, "Synthetic preview"),
            dialog,
            native(),
        )
        .unwrap();
    until_answered_in(&approvals, &line.batch_id).await;
    approvals.revoke_unredeemed(OTHER, "post_refused_before_intent");
    assert!(approvals.holds(&line.batch_id), "another batch's call");
    approvals.revoke_unredeemed(&line.batch_id, "post_refused_before_intent");
    assert!(!approvals.holds(&line.batch_id));
    assert_eq!(
        approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );

    // A dialog still open is the person's to answer: left held.
    let approvals = PostApprovals::new(directory.path());
    let dialog = dialog_with(ScriptedApproval::held(), 1).await;
    approvals
        .hold_pending(
            &line.batch_id,
            binding_of(&line, "Synthetic preview"),
            dialog,
            native(),
        )
        .unwrap();
    approvals.revoke_unredeemed(&line.batch_id, "post_refused_before_intent");
    assert!(approvals.holds(&line.batch_id), "an open dialog stays");

    // A dialog a call has joined (taken out of the slot) is that call's.
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Join(_)));
    approvals.revoke_unredeemed(&line.batch_id, "post_refused_before_intent");
    assert!(approvals.holds(&line.batch_id), "a joined dialog stays");

    // A refusal the person gave is kept for its own batch's next call.
    let approvals = PostApprovals::new(directory.path());
    hold_declined(&approvals, &line, &line.batch_id).await;
    approvals.revoke_unredeemed(&line.batch_id, "post_refused_before_intent");
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Refused(code) if code.code() == "import_approval_declined"
    ));

    // An approval a call has taken is not withdrawn from under it.
    let approvals = PostApprovals::new(directory.path());
    approvals.redeeming_for_test(&line.batch_id);
    approvals.revoke_unredeemed(&line.batch_id, "post_refused_before_intent");
    assert!(approvals.holds(&line.batch_id), "a taken approval stays");
}

/// Wait until `batch_id`'s held dialog in `approvals` has an answer stamped.
async fn until_answered_in(approvals: &PostApprovals, batch_id: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !approvals.answered_for_test(batch_id) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("the held dialog's answer was stamped");
}

/// The redeem-only pass inherits the early refusal (#857): a journal that lost
/// the batch between the passes refuses the second pass before its checks, and
/// the approval it was to redeem lapses instead of keeping the slot.
#[tokio::test]
async fn a_batch_lost_between_the_passes_does_not_strand_its_approval() {
    let (answer, line, directory, server, scripted) = two_pass_call_with(|server, _| {
        let journal = server.settings.data_dir.join("agent-import-ledger.jsonl");
        std::sync::Arc::new(move || std::fs::write(&journal, b"").unwrap())
    })
    .await;
    assert_eq!(
        result(&answer)["error"]["code"],
        "import_batch_not_found",
        "{answer}"
    );
    assert_eq!(scripted.counts(), [1], "no second dialog: {answer}");
    assert_eq!(intents(directory.path()), 0);
    assert!(!server.post_approvals.holds(&line.batch_id), "not stranded");
    assert!(matches!(server.post_approvals.begin(OTHER), Begin::Ask(_)));
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );
}

/// A transfer refusal found when the approval is redeemed is a refusal before the
/// intent like any other: the approval is withdrawn, nothing more is read from
/// Tally, nothing is sent, and the next call asks the person again.
#[tokio::test]
async fn a_skip_recorded_after_the_click_is_refused_in_the_redeeming_call_and_withdraws_the_approval(
) {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_row(&server, statement_row(), "Synthetic test only");
    let scripted = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    // the click lands, and a statement skips the row before the next call
    scripted.answer(true);
    until_answered(&server, &line.batch_id).await;
    skip_the_row(&server);
    let refused = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    let error = &result(&refused)["error"];
    assert_eq!(error["code"], "skip_row_paired_elsewhere", "{refused}");
    assert_eq!(error["skipped_rows"], json!([statement_row()]), "{refused}");
    let step = error["next_step"].as_str().unwrap();
    assert!(step.starts_with(SENT_FIRST), "{step}");
    assert!(step.ends_with(SENT_LAST), "{step}");
    assert!(!server.post_approvals.holds(&line.batch_id));
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );
    // the redeeming call read nothing: only the first call's reads were made
    assert_eq!(observed.len(), before_approval().len());
    assert_eq!(intents(directory.path()), 0);
}

// A master approval is a second kind in the same single slot. Everything below
// is held and redeemed through the same `PostApprovals`; only the kind differs.

mod masters {
    use super::*;
    use crate::agent::agent_import::approval::HeldRequest;
    use crate::agent::agent_import::master_post::MasterPostRequest;
    use crate::tally::approved_import::PostKind;
    use crate::tally::ledger_create_item::{
        AdmittedDutyHead, AdmittedLedgerKind, LedgerCreateItem, PartySide, VerifiedGstin,
    };
    use crate::tally::master_name::MasterName;
    use crate::tally::VerifiedCompanyIdentity;
    use bridge_tally_protocol::GstDutyHead;

    const LAB: &str = "BRIDGE MASTERS LAB";
    fn lab_guid() -> &'static str {
        crate::synthetic_guid(1)
    }
    const GSTIN: &str = "08ZZZZZ0000Z2ZP";
    const PREVIEW: &str = "Create ledger \"MLab Party\" under Sundry Debtors";
    const SHA: &str = "a2f4c3ea8b6a8c0d1e0b4f3a96d6e1d3c5b8f7a2e0b4c6d8f1a3b5c7d9e0f2a4";
    const ORIGIN: &str = "http://127.0.0.1:9000";

    fn company() -> VerifiedCompanyIdentity {
        VerifiedCompanyIdentity::test_fixture(LAB, lab_guid())
    }

    fn party(name: &str, gstin: Option<&str>, bill_wise: bool) -> LedgerCreateItem {
        LedgerCreateItem::new(
            MasterName::new(name).unwrap(),
            AdmittedLedgerKind::Party {
                side: PartySide::SundryDebtors,
                gstin: gstin.map(|value| VerifiedGstin::new(value).unwrap()),
                bill_wise,
            },
        )
    }

    fn item() -> LedgerCreateItem {
        party("MLab Party", Some(GSTIN), true)
    }

    fn binding(item: &LedgerCreateItem) -> ApprovalBinding {
        ApprovalBinding::masters(SHA, ORIGIN, &company(), &item.clone().into(), PREVIEW)
    }

    fn marks() -> AgentReadRequest {
        AgentReadRequest::parse(
            bridge_tally_protocol::xml_read_profiles::ReadOnlyProfile::CompanyListV2.render(),
        )
        .unwrap()
    }

    fn answered() -> Answered {
        Answered {
            approved: true,
            at: std::time::Instant::now(),
            at_wall: std::time::SystemTime::now(),
        }
    }

    /// An approval the masters dialog granted for `item`, with the request it
    /// was rendered for.
    fn granted_masters(item: &LedgerCreateItem) -> (ApprovedImport, MasterPostRequest) {
        (
            ApprovedImport::approved_masters_for_test(item.clone(), &company(), marks()),
            MasterPostRequest::render(item.clone(), &company()),
        )
    }

    fn hold_masters(approvals: &PostApprovals, batch_id: &str, item: &LedgerCreateItem) {
        let (request, held) = granted_masters(item);
        approvals
            .hold_approved(batch_id, binding(item), request, held, answered())
            .unwrap();
    }

    /// A master approval cannot be redeemed for a voucher post, and a voucher
    /// approval cannot be redeemed for a master post: the kind is refused as a
    /// changed binding, the approval lapses with a note that is not an approval,
    /// and the slot is open again.
    #[tokio::test]
    async fn a_master_approval_cannot_be_redeemed_for_a_voucher_post_and_the_reverse() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::new(directory.path());
        let voucher_binding = binding_of(&line, "Synthetic preview");
        // The control: each approval is redeemed for its own kind.
        let (request, held) = granted_masters(&item());
        approvals
            .hold_approved(&batch, binding(&item()), request, held, answered())
            .unwrap();
        let (taken, redeemed, held) = approvals
            .take_for_dispatch(&batch, &binding(&item()))
            .unwrap();
        assert_eq!(redeemed.post_kind(), PostKind::Masters);
        let HeldRequest::Masters(held) = held else {
            panic!("a master approval comes back with its master request");
        };
        assert_eq!(held.batch(), &item().into());
        assert_eq!(
            held.sha256(),
            bridge_tally_protocol::sha256_hex(held.xml().as_bytes())
        );
        assert!(redeemed.sends_exactly(held.xml()));
        drop(taken);

        // A master approval, a voucher redemption.
        hold_masters(&approvals, &batch, &item());
        assert_eq!(
            approvals.take_for_dispatch(&batch, &voucher_binding).err(),
            Some(ImportApprovalCode::BindingChanged)
        );
        let note = approvals.lapse_note(&batch).unwrap();
        assert_eq!(note["reason"], "approval_binding_changed");
        assert_eq!(note["redeemable"], false);
        assert!(matches!(approvals.begin(&batch), Begin::Ask(_)));

        // A voucher approval, a master redemption.
        let (request, answered_at, native) = granted(&line, 1).await;
        approvals
            .hold_approved(
                &batch,
                voucher_binding.clone(),
                request,
                native,
                answered_at,
            )
            .unwrap();
        assert_eq!(
            approvals.take_for_dispatch(&batch, &binding(&item())).err(),
            Some(ImportApprovalCode::BindingChanged)
        );
        assert!(matches!(approvals.begin(&batch), Begin::Ask(_)));
    }

    /// The binding of the two kinds is never equal, even for the same batch
    /// digest, endpoint and preview.
    #[tokio::test]
    async fn the_two_kinds_bind_differently_and_name_their_kind() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let voucher = binding_of(&line, PREVIEW);
        let masters = ApprovalBinding::masters(
            &line.sha256,
            line.endpoint_origin.as_deref().unwrap(),
            &company(),
            &item().into(),
            PREVIEW,
        );
        assert_ne!(voucher, masters);
        assert_eq!(voucher.kind(), PostKind::Vouchers);
        assert_eq!(masters.kind(), PostKind::Masters);
    }

    /// The approval is held beside the request it covers, and each of the
    /// three must be for the kind being posted, by kind: a binding of one
    /// kind with an approval or a held request of the other is refused, and so
    /// is a held request whose bytes are not the ones approved.
    #[tokio::test]
    async fn a_held_approval_whose_parts_disagree_on_kind_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::new(directory.path());
        let (voucher_request, voucher_answered, native) = granted(&line, 1).await;
        let fresh = binding(&item());
        let (masters_request, masters_held) = granted_masters(&item());
        let other_held = MasterPostRequest::render(party("Another", None, false), &company());

        // Masters binding, voucher approval.
        approvals
            .hold_approved(
                &batch,
                fresh.clone(),
                voucher_request,
                masters_held.clone(),
                voucher_answered,
            )
            .unwrap();
        assert_eq!(
            approvals.take_for_dispatch(&batch, &fresh).err(),
            Some(ImportApprovalCode::BindingChanged),
            "the approved request is a voucher's"
        );
        // Masters binding and approval, voucher held request.
        approvals
            .hold_approved(
                &batch,
                fresh.clone(),
                masters_request.clone(),
                native,
                answered(),
            )
            .unwrap();
        assert_eq!(
            approvals.take_for_dispatch(&batch, &fresh).err(),
            Some(ImportApprovalCode::BindingChanged),
            "the held request is a voucher's"
        );
        // Everything a master's, but the held bytes are another request's.
        approvals
            .hold_approved(
                &batch,
                fresh.clone(),
                masters_request.clone(),
                other_held,
                answered(),
            )
            .unwrap();
        assert_eq!(
            approvals.take_for_dispatch(&batch, &fresh).err(),
            Some(ImportApprovalCode::BindingChanged),
            "the held request is not the one approved"
        );
        // Voucher binding, master approval and held request.
        let voucher_binding = binding_of(&line, "Synthetic preview");
        approvals
            .hold_approved(
                &batch,
                voucher_binding.clone(),
                masters_request,
                masters_held,
                answered(),
            )
            .unwrap();
        assert_eq!(
            approvals.take_for_dispatch(&batch, &voucher_binding).err(),
            Some(ImportApprovalCode::BindingChanged),
            "the held request is a master's too"
        );
        // Voucher binding and held request, master approval: only the approved
        // request's own kind tells these apart.
        let (request, _) = granted_masters(&item());
        approvals
            .hold_approved(
                &batch,
                voucher_binding.clone(),
                request,
                native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap(),
                answered(),
            )
            .unwrap();
        assert_eq!(
            approvals.take_for_dispatch(&batch, &voucher_binding).err(),
            Some(ImportApprovalCode::BindingChanged),
            "only the approved request is a master's"
        );
    }

    /// Redeemed only for what the person was shown: every field of the item,
    /// the company tuple, the batch digest, the endpoint and the preview. Each
    /// change is refused, and the approval lapses.
    #[tokio::test]
    async fn a_master_redemption_for_anything_else_is_refused_and_lapses() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::new(directory.path());
        let base = item();
        let other_company =
            VerifiedCompanyIdentity::test_fixture(LAB, "00000000-0000-4000-8000-000000000002");
        let renamed_company = VerifiedCompanyIdentity::test_fixture("Another Lab", lab_guid());
        let renumbered_company = VerifiedCompanyIdentity::from_observed_companies(
            LAB.to_string(),
            crate::tally::test_company_guid(lab_guid()),
            "2".to_string(),
            "20260401".to_string(),
            &[bridge_tally_protocol::TallyCompany {
                name: LAB.to_string(),
                guid: Some(lab_guid().to_string()),
                company_number: Some("2".to_string()),
                books_from: Some("20260401".to_string()),
            }],
        )
        .unwrap();
        let fresh_bindings: Vec<(&str, ApprovalBinding)> = vec![
            ("name", binding(&party("MLab Party 2", Some(GSTIN), true))),
            ("gstin absent", binding(&party("MLab Party", None, true))),
            (
                "gstin other",
                binding(&party("MLab Party", Some("27ZZZZZ0000Z1ZQ"), true)),
            ),
            (
                "bill-wise",
                binding(&party("MLab Party", Some(GSTIN), false)),
            ),
            (
                "side",
                binding(&LedgerCreateItem::new(
                    MasterName::new("MLab Party").unwrap(),
                    AdmittedLedgerKind::Party {
                        side: PartySide::SundryCreditors,
                        gstin: Some(VerifiedGstin::new(GSTIN).unwrap()),
                        bill_wise: true,
                    },
                )),
            ),
            (
                "kind",
                binding(&LedgerCreateItem::new(
                    MasterName::new("MLab Party").unwrap(),
                    AdmittedLedgerKind::Suspense,
                )),
            ),
            (
                "duty head",
                binding(&LedgerCreateItem::new(
                    MasterName::new("MLab Party").unwrap(),
                    AdmittedLedgerKind::GstDuty {
                        head: AdmittedDutyHead::new(GstDutyHead::SgstUtgst).unwrap(),
                    },
                )),
            ),
            (
                "digest",
                ApprovalBinding::masters(
                    &"0".repeat(64),
                    ORIGIN,
                    &company(),
                    &base.clone().into(),
                    PREVIEW,
                ),
            ),
            (
                "endpoint",
                ApprovalBinding::masters(
                    SHA,
                    "http://127.0.0.1:1",
                    &company(),
                    &base.clone().into(),
                    PREVIEW,
                ),
            ),
            (
                "company guid",
                ApprovalBinding::masters(
                    SHA,
                    ORIGIN,
                    &other_company,
                    &base.clone().into(),
                    PREVIEW,
                ),
            ),
            (
                "company name",
                ApprovalBinding::masters(
                    SHA,
                    ORIGIN,
                    &renamed_company,
                    &base.clone().into(),
                    PREVIEW,
                ),
            ),
            (
                "company number",
                ApprovalBinding::masters(
                    SHA,
                    ORIGIN,
                    &renumbered_company,
                    &base.clone().into(),
                    PREVIEW,
                ),
            ),
            (
                "preview",
                ApprovalBinding::masters(
                    SHA,
                    ORIGIN,
                    &company(),
                    &base.clone().into(),
                    "Another preview",
                ),
            ),
        ];
        for (case, fresh) in fresh_bindings {
            assert_ne!(fresh, binding(&base), "{case} must differ from the base");
            hold_masters(&approvals, &batch, &base);
            assert_eq!(
                approvals.take_for_dispatch(&batch, &fresh).err(),
                Some(ImportApprovalCode::BindingChanged),
                "{case}"
            );
            let note = approvals.lapse_note(&batch).unwrap();
            assert_eq!(note["reason"], "approval_binding_changed", "{case}");
            assert!(matches!(approvals.begin(&batch), Begin::Ask(_)), "{case}");
        }
    }

    /// Spent once, under the lock, before an intent: a second redemption (in
    /// use, not revoked), a second spend, and a spend after a revocation are
    /// refused, for a master approval as for a voucher's.
    #[tokio::test]
    async fn a_master_approval_is_spent_once_and_never_after_a_revocation() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::new(directory.path());
        let fresh = binding(&item());
        hold_masters(&approvals, &batch, &item());
        let (taken, _, _) = approvals.take_for_dispatch(&batch, &fresh).unwrap();
        assert_eq!(
            approvals.take_for_dispatch(&batch, &fresh).err(),
            Some(ImportApprovalCode::InUse)
        );
        approvals.spend(&batch, taken.id()).unwrap();
        assert_eq!(
            approvals.spend(&batch, taken.id()).err(),
            Some(UnderLockRefusal::ApprovalRevoked)
        );
        drop(taken);
        assert!(
            approvals.lapse_note(&batch).is_none(),
            "a spent approval leaves no note"
        );
        assert!(
            approvals.take_for_dispatch(&batch, &fresh).is_err(),
            "nothing is left to redeem again"
        );

        hold_masters(&approvals, &batch, &item());
        let (taken, _, _) = approvals.take_for_dispatch(&batch, &fresh).unwrap();
        approvals.revoke(&batch, "request_cancelled");
        assert_eq!(
            approvals.spend(&batch, taken.id()).err(),
            Some(UnderLockRefusal::ApprovalRevoked)
        );
        assert_eq!(
            approvals.lapse_note(&batch).unwrap()["reason"],
            "request_cancelled"
        );
    }

    /// An approval not redeemed in time lapses with a note, whichever kind it
    /// is for, and a late redemption is refused as expired.
    #[tokio::test]
    async fn an_expired_master_approval_lapses_with_a_note() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::with_ttl(directory.path(), Duration::from_millis(1));
        hold_masters(&approvals, &batch, &item());
        std::thread::sleep(Duration::from_millis(5));
        assert!(matches!(approvals.begin(&batch), Begin::Ask(_)));
        let note = approvals.lapse_note(&batch).unwrap();
        assert_eq!(note["reason"], "approval_expired");
        assert_eq!(note["redeemable"], false);

        hold_masters(&approvals, &batch, &item());
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(
            approvals.take_for_dispatch(&batch, &binding(&item())).err(),
            Some(ImportApprovalCode::Expired)
        );
    }

    /// A master approval holds the same single slot: nothing else is held
    /// beside it, and it does not survive its process.
    #[tokio::test]
    async fn a_master_approval_shares_the_one_slot_and_dies_with_its_process() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::new(directory.path());
        hold_masters(&approvals, &batch, &item());
        let (request, held) = granted_masters(&item());
        assert_eq!(
            approvals
                .hold_approved(OTHER, binding(&item()), request, held, answered())
                .err(),
            Some(FailureCode::from(ImportApprovalCode::Busy))
        );
        assert!(matches!(
            approvals.begin(OTHER),
            Begin::Busy("post_approval_busy")
        ));
        drop(approvals);
        let restarted = PostApprovals::new(directory.path());
        assert!(matches!(restarted.begin(&batch), Begin::Ask(_)));
        assert_eq!(
            restarted.lapse_note(&batch).unwrap()["reason"],
            "process_ended"
        );
        assert!(restarted
            .take_for_dispatch(&batch, &binding(&item()))
            .is_err());
    }

    /// A master dialog left open is held, joined, and redeemed like a voucher's.
    #[tokio::test]
    async fn a_held_master_dialog_is_joined_then_redeemed_for_its_own_kind() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::new(directory.path());
        let scripted = ScriptedApproval::approving();
        let dialog = SCRIPTED_APPROVAL
            .scope(scripted.clone(), async {
                PendingPostApproval::ask_masters(
                    item().into(),
                    company(),
                    PREVIEW.to_string(),
                    marks(),
                )
            })
            .await;
        approvals
            .hold_pending(
                &batch,
                binding(&item()),
                dialog,
                MasterPostRequest::render(item(), &company()),
            )
            .unwrap();
        let Begin::Join(dialog) = approvals.begin(&batch) else {
            panic!("a held dialog is joined");
        };
        let answer = dialog
            .answer_within(Duration::from_secs(5))
            .await
            .ok()
            .expect("answered");
        assert!(matches!(
            approvals.settle_join(&batch, Ok(answer)),
            Joined::Approved
        ));
        assert_eq!(scripted.masters(), vec![PREVIEW.to_string()]);
        // Redeemed for a voucher post, refused; the dialog's answer is spent
        // on the refusal.
        assert_eq!(
            approvals
                .take_for_dispatch(&batch, &binding_of(&line, "Synthetic preview"))
                .err(),
            Some(ImportApprovalCode::BindingChanged)
        );
        assert!(matches!(approvals.begin(&batch), Begin::Ask(_)));
    }

    /// A call that names a batch of the other kind withdraws nothing: a voucher
    /// tool given a master batch id leaves the master approval held, a master
    /// tool given a voucher batch id leaves the voucher approval held, and each
    /// kind's own withdrawal still works.
    #[tokio::test]
    async fn withdrawing_a_post_of_one_kind_leaves_the_other_kinds_approval() {
        let directory = tempfile::tempdir().unwrap();
        let (_server, line) = held_line(directory.path());
        let batch = line.batch_id.clone();
        let approvals = PostApprovals::new(directory.path());
        let held_master = |approvals: &PostApprovals| hold_masters(approvals, &batch, &item());
        let redeemable =
            |approvals: &PostApprovals| matches!(approvals.begin(&batch), Begin::Redeem(_));

        // A master approval, withdrawn as a voucher post: kept.
        held_master(&approvals);
        approvals.revoke_unredeemed(&batch, "post_refused_before_intent");
        assert!(redeemable(&approvals), "revoke_unredeemed (voucher)");
        approvals.revoke(&batch, "batch_already_dispatched");
        assert!(redeemable(&approvals), "revoke (voucher)");
        approvals.revoke_of(PostKind::Vouchers, &batch, "request_cancelled");
        assert!(redeemable(&approvals), "revoke_of (voucher)");
        // Withdrawn as a master post: gone, with a note.
        approvals.revoke_unredeemed_of(PostKind::Masters, &batch, "post_refused_before_intent");
        assert!(matches!(approvals.begin(&batch), Begin::Ask(_)));
        assert_eq!(
            approvals.lapse_note(&batch).unwrap()["reason"],
            "post_refused_before_intent"
        );
        held_master(&approvals);
        approvals.revoke_of(PostKind::Masters, &batch, "request_cancelled");
        assert!(matches!(approvals.begin(&batch), Begin::Ask(_)));

        // A voucher approval, withdrawn as a master post: kept.
        let (request, answered_at, native) = granted(&line, 1).await;
        approvals
            .hold_approved(
                &batch,
                binding_of(&line, "Synthetic preview"),
                request,
                native,
                answered_at,
            )
            .unwrap();
        approvals.revoke_unredeemed_of(PostKind::Masters, &batch, "post_refused_before_intent");
        assert!(redeemable(&approvals), "revoke_unredeemed_of (masters)");
        approvals.revoke_of(PostKind::Masters, &batch, "request_cancelled");
        assert!(redeemable(&approvals), "revoke_of (masters)");
        approvals.revoke_unredeemed(&batch, "post_refused_before_intent");
        assert!(matches!(approvals.begin(&batch), Begin::Ask(_)));
    }
}

/// A dialog for `vouchers` vouchers, answered as `scripted` decides, that
/// tells `note` if its box did not fit the screen (#1832).
async fn dialog_noting(
    scripted: ScriptedApproval,
    vouchers: usize,
    note: Option<Box<dyn FnOnce() + Send>>,
) -> PendingPostApproval {
    SCRIPTED_APPROVAL
        .scope(scripted, async {
            PendingPostApproval::ask(
                "<ENVELOPE/>".into(),
                "Synthetic preview".into(),
                vec![bridge_tally_core::TallyDate::parse("20260901").unwrap(); vouchers],
                high_water_read(),
                high_water_read(),
                cash_binding(),
                None,
                high_water_read(),
                high_water_read(),
                note,
            )
        })
        .await
}

/// A batch of `count` Journals made from the saved one.
fn batch_of(one: &ImportLedgerLine, count: usize) -> ImportLedgerLine {
    let mut batch = one.clone();
    for at in 1..count {
        let mut next = one.vouchers[0].clone();
        next.bridge_txn_id = format!("journal-583-{}", at + 1);
        batch.vouchers.push(next);
    }
    batch
}

/// The totals form leaves out the voucher lines and says why, the listed form
/// shows them, and one voucher has no other form (#1832).
#[test]
fn the_totals_form_is_the_listed_forms_fallback_text_and_nothing_else() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let (one, _) = saved_batch(&server);
    let endpoint = server.settings.endpoint.clone();
    let footer = agent_post_timing_lines();
    let form = |line: &ImportLedgerLine, form| {
        review_preview_with_form(line, &endpoint, &footer, form).unwrap()
    };
    let two = batch_of(&one, 2);
    let listed = form(&two, PreviewForm::Listed);
    let totals = form(&two, PreviewForm::TotalsOnly);
    let voucher_line =
        "Journal 1-Sep-2026  12.5  Dr \"WR2 Sales\"  Cr \"Cash\"  \"Synthetic test only\"";
    assert!(listed.lines().any(|text| text == voucher_line), "{listed}");
    assert!(!listed.contains(VOUCHER_LINES_DO_NOT_FIT), "{listed}");
    assert!(!totals.lines().any(|text| text == voucher_line), "{totals}");
    assert!(totals.contains(VOUCHER_LINES_DO_NOT_FIT), "{totals}");
    assert!(totals.lines().count() < listed.lines().count());
    // Everything the person checks first is the same in both.
    let head = |text: &str| text.lines().take(6).collect::<Vec<_>>().join("\n");
    assert_eq!(head(&listed), head(&totals));
    // The same text the cap fallback gives a batch whose lines do not fit.
    assert_eq!(totals, form(&two, PreviewForm::TotalsOnly), "deterministic");
    // One voucher has no shorter form.
    assert_eq!(
        form(&one, PreviewForm::Listed),
        form(&one, PreviewForm::TotalsOnly)
    );
    // A refusal before the lines is kept: a batch past the limit shows its
    // sentence in both forms.
    let many = batch_of(&one, BATCH_REVIEW_MAX_VOUCHER_LINES + 1);
    assert_eq!(
        form(&many, PreviewForm::Listed),
        form(&many, PreviewForm::TotalsOnly)
    );
}

/// What the person was shown includes which form: the same preview bound as
/// the other form is another binding (#1832).
#[test]
fn a_binding_names_its_form() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let ledgers = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue(),
        "WR2 Unicode Lab",
        GUID,
    )
    .unwrap()
    .bind_selected(["Cash".to_string()])
    .unwrap();
    let listed = ApprovalBinding::new(&line, "Preview", &ledgers, PreviewForm::Listed);
    let totals = ApprovalBinding::new(&line, "Preview", &ledgers, PreviewForm::TotalsOnly);
    assert_eq!(
        listed,
        ApprovalBinding::new(&line, "Preview", &ledgers, PreviewForm::Listed)
    );
    assert_ne!(listed, totals);
}

/// A batch whose listed box did not fit the screen is asked again as totals
/// only; another batch is not; a withdrawal, its time running out, and the cap
/// end it (#1832).
#[tokio::test]
async fn a_noted_batch_is_asked_again_as_totals_only_for_as_long_as_it_is_remembered() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Ask(PreviewForm::Listed)
    ));
    approvals.note_listed_did_not_fit(&line.batch_id)();
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Ask(PreviewForm::TotalsOnly)
    ));
    assert!(matches!(
        approvals.begin(OTHER),
        Begin::Ask(PreviewForm::Listed)
    ));
    // Asked as often as it is asked: nothing but a withdrawal or time ends it.
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Ask(PreviewForm::TotalsOnly)
    ));
    approvals.revoke(&line.batch_id, "test");
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Ask(PreviewForm::Listed)
    ));

    let brief = PostApprovals::with_ttl(directory.path(), Duration::from_millis(100));
    brief.note_listed_did_not_fit(&line.batch_id)();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        matches!(brief.begin(&line.batch_id), Begin::Ask(PreviewForm::Listed)),
        "aged out"
    );

    // Noting a batch again replaces its note, so repeats never crowd out
    // another batch's.
    let again = PostApprovals::new(directory.path());
    again.note_listed_did_not_fit(OTHER)();
    for _ in 0..=MAX_KEPT_REFUSALS + 8 {
        again.note_listed_did_not_fit(&line.batch_id)();
    }
    assert!(matches!(
        again.begin(OTHER),
        Begin::Ask(PreviewForm::TotalsOnly)
    ));

    let batch = |i: usize| format!("bridge-00000000-0000-4000-8000-{i:012}");
    for i in 0..=MAX_KEPT_REFUSALS {
        approvals.note_listed_did_not_fit(&batch(i))();
    }
    assert!(
        matches!(approvals.begin(&batch(0)), Begin::Ask(PreviewForm::Listed)),
        "the oldest was dropped"
    );
    for kept in [batch(1), batch(MAX_KEPT_REFUSALS)] {
        assert!(matches!(
            approvals.begin(&kept),
            Begin::Ask(PreviewForm::TotalsOnly)
        ));
    }
}

/// Only a dialog that reports a box that did not fit, and only one given the
/// note, makes a batch remembered; the dialog still refuses as it did (#1832).
#[tokio::test]
async fn only_a_box_that_did_not_fit_notes_its_batch() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let wait = Duration::from_secs(5);
    let batch = line.batch_id.as_str();

    // A box that did not fit: refused as too large, and noted.
    let approvals = PostApprovals::new(directory.path());
    let note = approvals.note_listed_did_not_fit(batch);
    let dialog = dialog_noting(ScriptedApproval::too_tall_first(1), 2, Some(note)).await;
    let (answer, answered) = dialog.answer_within(wait).await.ok().expect("answered");
    assert_eq!(
        answer.err(),
        Some(DialogRefusal::Post(PostDialogRefusal::TooLarge))
    );
    assert!(!answered.approved);
    assert!(matches!(
        approvals.begin(batch),
        Begin::Ask(PreviewForm::TotalsOnly)
    ));

    // The totals box, asked with no note, is approved or refused on its own.
    let again = dialog_noting(ScriptedApproval::approving(), 2, None).await;
    assert!(again.answer_within(wait).await.ok().unwrap().0.is_ok());

    // An approval, a decline, and a box that did not fit but was given no note
    // (the totals box, one voucher) record nothing.
    for (scripted, vouchers, note_given, noted) in [
        (ScriptedApproval::approving(), 2, true, false),
        (ScriptedApproval::declining(), 2, true, false),
        (ScriptedApproval::too_tall_first(1), 2, false, false),
        (ScriptedApproval::too_tall_first(1), 2, true, true),
    ] {
        let approvals = PostApprovals::new(directory.path());
        let note = note_given.then(|| approvals.note_listed_did_not_fit(batch));
        let dialog = dialog_noting(scripted, vouchers, note).await;
        let _ = dialog.answer_within(wait).await.ok().expect("answered");
        let form = if noted {
            PreviewForm::TotalsOnly
        } else {
            PreviewForm::Listed
        };
        assert!(
            matches!(approvals.begin(batch), Begin::Ask(shown) if shown == form),
            "{noted}"
        );
    }
}

/// Only a text that lists the vouchers one line each says so: a batch of more
/// than ten vouchers, and the totals form of any batch, stand in for the lines,
/// so a box of theirs that does not fit is not one the totals can shrink
/// (#1832).
#[test]
fn only_a_text_that_lists_the_vouchers_says_it_lists_them() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let (one, _) = saved_batch(&server);
    let endpoint = server.settings.endpoint.clone();
    let footer = agent_post_timing_lines();
    let lists = |count: usize, form| {
        review_text(&batch_of(&one, count), &endpoint, &footer, form)
            .unwrap()
            .lists_vouchers()
    };
    assert!(lists(2, PreviewForm::Listed));
    assert!(lists(10, PreviewForm::Listed));
    // over ten vouchers: the lines are not shown whichever form is asked
    assert!(!lists(11, PreviewForm::Listed));
    assert!(!lists(50, PreviewForm::Listed));
    // the totals form never lists
    assert!(!lists(2, PreviewForm::TotalsOnly));
    assert!(!lists(10, PreviewForm::TotalsOnly));
    // one voucher is the voucher: no lines to stand in for
    assert!(!review_text(&one, &endpoint, &footer, PreviewForm::Listed)
        .unwrap()
        .lists_vouchers());
}

/// A batch of two whose box with the voucher lines does not fit the screen
/// (#1832): the first call is refused as too large and posts nothing, the
/// second asks the person for the totals only, and a later call posts what the
/// person approved. The three calls run the whole path, so a form lost between
/// the ask, the held approval and the redemption fails here.
///
/// Each step waits on an event (#2551): the totals dialog's opening before its
/// preview is read, and the click's stamp before the third call. The third
/// call decides to redeem before any Tally request, so how long its checks
/// then take does not decide whether it posts.
#[tokio::test]
async fn a_batch_too_tall_for_the_screen_is_asked_again_as_totals_and_posted_by_a_later_call() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    plans.extend(before_approval());
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_two(&server);

    // 1. The box with the voucher lines does not fit: refused, nothing held.
    let too_tall = ScriptedApproval::too_tall_first(1);
    let refused = SCRIPTED_APPROVAL
        .scope(
            too_tall.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&refused)["error"]["code"],
        "import_review_too_large",
        "{refused}"
    );
    assert_eq!(intents(directory.path()), 0);
    assert!(!server.post_approvals.holds(&line.batch_id));
    let listed = too_tall.previews();
    assert_eq!(listed.len(), 1);
    assert!(
        !listed[0].contains(VOUCHER_LINES_DO_NOT_FIT),
        "{}",
        listed[0]
    );

    // 2. Asked again: the totals only, and the dialog stays open for the person.
    let held = ScriptedApproval::held();
    let pending = SCRIPTED_APPROVAL
        .scope(held.clone(), server.call_tool("post_import", args.clone()))
        .await;
    assert_eq!(
        result(&pending)["approval"]["state"],
        "pending",
        "{pending}"
    );
    // The preview is recorded on the dialog's own task as it opens.
    tokio::time::timeout(HANG_GUARD, held.opened())
        .await
        .unwrap_or_else(|_| panic!("the totals dialog did not open within {HANG_GUARD:?}"));
    let totals = held.previews();
    assert_eq!(totals.len(), 1);
    assert!(
        totals[0].contains(VOUCHER_LINES_DO_NOT_FIT),
        "{}",
        totals[0]
    );
    assert_ne!(totals[0], listed[0]);
    assert_eq!(
        held.counts(),
        [2],
        "the person was asked about both vouchers"
    );

    // 3. The person approves it; the next call posts it, once, as the batch
    // the person approved.
    held.answer(true);
    until_answered(&server, &line.batch_id).await;
    let posted = server.call_tool("post_import", args).await;
    let observed = sent_after(simulator, &posted);
    assert_eq!(result(&posted)["attempt_recorded"], true, "{posted}");
    assert_eq!(
        dispatch_intent(directory.path())["batch_id"],
        line.batch_id.as_str()
    );
    assert!(observed.len() > post_at, "the POST was sent: {posted}");
    assert_eq!(held.counts(), [2], "nobody was asked a third time");
}

/// The same refusal, then the totals box does not fit either: refused again and
/// nothing posted. The totals ask notes nothing of its own, and the first
/// refusal's note stands, so the next ask is the totals again until the note
/// runs out (#1832).
#[tokio::test]
async fn a_totals_box_that_does_not_fit_either_is_refused_and_the_next_ask_is_the_totals_again() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_two(&server);
    let scripted = ScriptedApproval::too_tall_first(2);
    for _ in 0..2 {
        let refused = SCRIPTED_APPROVAL
            .scope(
                scripted.clone(),
                server.call_tool("post_import", args.clone()),
            )
            .await;
        assert_eq!(
            result(&refused)["error"]["code"],
            "import_review_too_large",
            "{refused}"
        );
    }
    let previews = scripted.previews();
    assert_eq!(previews.len(), 2);
    assert!(!previews[0].contains(VOUCHER_LINES_DO_NOT_FIT));
    assert!(previews[1].contains(VOUCHER_LINES_DO_NOT_FIT));
    assert_eq!(intents(directory.path()), 0);
    assert!(!server.post_approvals.holds(&line.batch_id));
    // The totals ask recorded nothing of its own, and the note from the first
    // refusal is still there: the next ask is the totals again.
    assert!(matches!(
        server.post_approvals.begin(&line.batch_id),
        Begin::Ask(PreviewForm::TotalsOnly)
    ));
    drop(simulator);
}

/// The totals form's approval answered too late for its call to post it is held
/// and redeemed by the next call as the same form: the redeem rebuilds the
/// totals text, not the voucher lines, and posts exactly the batch (#1832).
#[tokio::test]
async fn a_totals_approval_held_for_the_next_call_is_redeemed_as_totals() {
    let mut plans = before_approval();
    plans.extend(before_approval());
    plans.extend(before_approval());
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    // A post measured at the whole ceiling never fits in the answering call.
    server.post_approvals = std::sync::Arc::new(PostApprovals::with_measured_post(
        directory.path(),
        CALL_CEILING,
    ));
    let (line, args) = saved_batch_of_two(&server);
    let too_tall = ScriptedApproval::too_tall_first(1);
    let refused = SCRIPTED_APPROVAL
        .scope(
            too_tall.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&refused)["error"]["code"],
        "import_review_too_large",
        "{refused}"
    );

    let approving = ScriptedApproval::approving();
    let approved = SCRIPTED_APPROVAL
        .scope(
            approving.clone(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        result(&approved)["approval"]["state"],
        "approved",
        "{approved}"
    );
    assert!(approving.previews()[0].contains(VOUCHER_LINES_DO_NOT_FIT));
    assert_eq!(intents(directory.path()), 0);
    assert!(server.post_approvals.holds(&line.batch_id));

    // A call that is given a dialog that would approve the voucher lines, and
    // would show them: it must not be reached, the held approval is redeemed.
    let again = ScriptedApproval::approving();
    let posted = SCRIPTED_APPROVAL
        .scope(again.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(result(&posted)["attempt_recorded"], true, "{posted}");
    assert!(again.previews().is_empty(), "nobody was asked again");
    assert_eq!(
        dispatch_intent(directory.path())["batch_id"],
        line.batch_id.as_str()
    );
    assert!(observed.len() > post_at, "{posted}");
}

/// Another batch's approval answers nothing about this one. While another
/// batch's approval is held, no time left is reported for this batch and a
/// dispatch of this batch takes nothing; while it is taken, a redemption of
/// this batch is refused as revoked (nothing of its own is held), never as in
/// use. Kills the tool's survivors on the batch guards of `approval_remaining`,
/// `take_for_dispatch` and `begin_redeem` (#2058).
#[tokio::test]
async fn another_batchs_approval_is_never_this_batchs_time_or_use() {
    const OTHER: &str = "bridge-00000000-0000-4000-8000-000000000587";
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let approvals = PostApprovals::with_ttl(directory.path(), Duration::from_secs(60));
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(OTHER, binding.clone(), request, native, answered)
        .unwrap();
    assert_eq!(
        approvals.approval_remaining(&line.batch_id),
        None,
        "another batch's approval"
    );
    assert!(
        approvals
            .approval_remaining(OTHER)
            .is_some_and(|left| left > Duration::from_secs(30)),
        "its own approval, just clicked, has most of its time left"
    );
    assert_eq!(
        approvals.take_for_dispatch(&line.batch_id, &binding).err(),
        Some(ImportApprovalCode::Revoked),
        "dispatch: another batch's held approval"
    );

    let (taken, _, _) = approvals.take_for_dispatch(OTHER, &binding).unwrap();
    assert_eq!(
        approvals.begin_redeem(&line.batch_id).err(),
        Some(ImportApprovalCode::Revoked),
        "redeem: another batch's taken approval"
    );
    drop(taken);
}

/// A lapse note is read whole up to its cap and not at all past it. A note of
/// exactly the cap, ending on its closing brace, is read; the same note with
/// one more byte is refused, although its first cap of bytes would parse.
/// Kills the tool's four survivors on the cap in `lapse_note` (#2058).
#[tokio::test]
async fn a_lapse_note_is_read_up_to_its_cap_and_refused_past_it() {
    /// `MAX_LAPSE_NOTE_BYTES` in agent_import_approval.rs, which is private.
    const CAP: usize = 4_096;
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(
            &line.batch_id,
            binding_of(&line, "Synthetic preview"),
            request,
            native,
            answered,
        )
        .unwrap();
    approvals.revoke(&line.batch_id, "test_reset");
    assert!(approvals.lapse_note(&line.batch_id).is_some(), "a note");
    let note = std::fs::read_dir(directory.path().join("imports"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().ends_with(".approval_lapse.json"))
        .unwrap();

    let fill = CAP - r#"{"reason":""}"#.len();
    let at_cap = format!(r#"{{"reason":"{}"}}"#, "a".repeat(fill));
    assert_eq!(at_cap.len(), CAP);
    std::fs::write(&note, &at_cap).unwrap();
    assert_eq!(
        approvals
            .lapse_note(&line.batch_id)
            .and_then(|note| note["reason"].as_str().map(str::len)),
        Some(fill),
        "exactly the cap is read whole"
    );

    std::fs::write(&note, format!("{at_cap} ")).unwrap();
    assert_eq!(
        approvals.lapse_note(&line.batch_id),
        None,
        "one byte past the cap is refused"
    );
}

/// A redemption ended late releases only itself. Dropped after its approval
/// was revoked and the batch approved and taken again, it leaves the newer
/// redemption in use. Kills the tool's survivor on `release_unspent`'s
/// batch-and-id test (#2058).
#[tokio::test]
async fn a_stale_redemption_releases_nothing_of_a_newer_one() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let approvals = PostApprovals::new(directory.path());
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    let (stale, _, _) = approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .unwrap();
    approvals.revoke(&line.batch_id, "test_reset");

    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    let (newer, _, _) = approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .unwrap();
    drop(stale);
    assert_eq!(
        approvals.begin_redeem(&line.batch_id).err(),
        Some(ImportApprovalCode::InUse),
        "the newer redemption is still taken"
    );
    drop(newer);
}

/// An approval given `wall_ago` ago on the wall clock and `mono_ago` ago on
/// the monotonic one, approved.
fn answered_ago(mono_ago: Duration, wall_ago: Option<Duration>, wall_ahead: Duration) -> Answered {
    let now = std::time::SystemTime::now();
    Answered {
        approved: true,
        at: std::time::Instant::now()
            .checked_sub(mono_ago)
            .expect("the monotonic clock reaches back that far"),
        at_wall: match wall_ago {
            Some(ago) => now - ago,
            None => now + wall_ahead,
        },
    }
}

/// A batch's time is past when either clock says so: the wall clock alone, or
/// the monotonic clock alone, ends it. A click the wall clock dates after now
/// is counted on the monotonic clock only, not as past its time (#2058).
#[tokio::test]
async fn an_approval_is_past_its_time_on_either_clock_and_not_for_a_click_dated_ahead() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let approvals = PostApprovals::with_ttl(directory.path(), Duration::from_secs(60));
    let old = Duration::from_secs(120);
    let cases = [
        (
            "wall clock",
            answered_ago(Duration::ZERO, Some(old), Duration::ZERO),
            true,
        ),
        (
            "monotonic clock",
            answered_ago(old, Some(Duration::ZERO), Duration::ZERO),
            true,
        ),
        (
            "dated ahead",
            answered_ago(Duration::ZERO, None, Duration::from_secs(3_600)),
            false,
        ),
    ];
    for (case, answered, past) in cases {
        let (request, _, native) = granted(&line, 1).await;
        approvals
            .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
            .unwrap();
        let left = approvals.approval_remaining(&line.batch_id).expect(case);
        if past {
            assert_eq!(left, Duration::ZERO, "{case}");
        } else {
            assert!(left > Duration::from_secs(30), "{case}: {left:?}");
        }
        approvals.revoke(&line.batch_id, "test_reset");
    }
}

/// A batch refused twice before any call reads it keeps only the newer
/// refusal: it is returned once, and the next call asks again (#2058).
#[tokio::test]
async fn a_second_refusal_of_a_batch_replaces_the_first() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    for _ in 0..2 {
        hold_declined(&approvals, &line, &line.batch_id).await;
        assert!(matches!(approvals.begin(OTHER), Begin::Ask(_)));
    }
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Refused(code) if code.code() == "import_approval_declined"
    ));
    assert!(
        matches!(approvals.begin(&line.batch_id), Begin::Ask(_)),
        "one refusal was kept, not two"
    );
}

/// A refusal already past its time when it is settled is not kept, so it never
/// pushes a live one out at the cap (#2058).
#[tokio::test]
async fn a_refusal_past_its_time_pushes_no_live_one_out() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let ttl = Duration::from_secs(3);
    let approvals = PostApprovals::with_ttl(directory.path(), ttl);
    let late = dialog_with(ScriptedApproval::declining(), 1).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while late.refusal().is_none() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("the dialog was declined");
    tokio::time::sleep(ttl + Duration::from_millis(100)).await;

    let batch = |i: usize| format!("bridge-00000000-0000-4000-8000-{i:012}");
    for i in 0..MAX_KEPT_REFUSALS {
        hold_declined(&approvals, &line, &batch(i)).await;
        assert!(matches!(approvals.begin(OTHER), Begin::Ask(_)));
    }
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    approvals
        .hold_pending(
            &batch(MAX_KEPT_REFUSALS),
            binding_of(&line, "Synthetic preview"),
            late,
            native,
        )
        .unwrap();
    assert!(matches!(approvals.begin(OTHER), Begin::Ask(_)));
    assert!(
        matches!(
            approvals.begin(&batch(0)),
            Begin::Refused(code) if code.code() == "import_approval_declined"
        ),
        "the oldest live refusal is still kept"
    );
    assert!(
        matches!(approvals.begin(&batch(MAX_KEPT_REFUSALS)), Begin::Ask(_)),
        "the one past its time was not kept"
    );
}

/// A redeem that finds this batch's approval past its time lets it go at once,
/// with its note: nothing is left held for the next call to settle (#2058).
#[tokio::test]
async fn a_late_redeem_lets_the_approval_go_with_its_note_at_once() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::with_ttl(directory.path(), Duration::from_millis(1));
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(
            &line.batch_id,
            binding_of(&line, "Synthetic preview"),
            request,
            native,
            answered,
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(
        approvals.begin_redeem(&line.batch_id).err(),
        Some(ImportApprovalCode::Expired)
    );
    assert!(!approvals.holds(&line.batch_id), "let go by the redeem");
    assert_eq!(
        approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "approval_expired"
    );
}

/// `begin` names what it finds: a taken approval is in use, and a dialog that
/// another call has taken to wait on is waited on, never refused as busy
/// (#2058).
#[tokio::test]
async fn begin_names_a_taken_approval_in_use_and_a_joined_dialog_waiting() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let approvals = PostApprovals::new(directory.path());
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    let taken = approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .unwrap();
    assert!(matches!(
        approvals.begin(&line.batch_id),
        Begin::Busy("import_approval_in_use")
    ));
    drop(taken);

    let scripted = ScriptedApproval::held();
    let dialog = dialog_with(scripted.clone(), 1).await;
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    approvals
        .hold_pending(&line.batch_id, binding, dialog, native)
        .unwrap();
    let Begin::Join(joined) = approvals.begin(&line.batch_id) else {
        panic!("the first call joins the open dialog");
    };
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Waiting));
    drop(joined);
}

/// Hold, for `batch_id`, a dialog nobody has answered yet.
async fn hold_open(
    approvals: &PostApprovals,
    line: &ImportLedgerLine,
    batch_id: &str,
) -> Result<(), FailureCode> {
    let dialog = dialog_with(ScriptedApproval::held(), 1).await;
    let native = native_post_request(line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    approvals.hold_pending(
        batch_id,
        binding_of(line, "Synthetic preview"),
        dialog,
        native,
    )
}

/// A dialog held is never replaced: a second hold, of any batch, is refused,
/// and the first stays held (#2058).
#[tokio::test]
async fn a_second_hold_is_refused_and_the_first_stays() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    hold_open(&approvals, &line, &line.batch_id).await.unwrap();
    assert_eq!(
        hold_open(&approvals, &line, OTHER).await.err(),
        Some(FailureCode::from(ImportApprovalCode::Busy))
    );
    assert!(approvals.holds(&line.batch_id), "the first is still held");
    assert!(matches!(approvals.begin(&line.batch_id), Begin::Join(_)));
}

/// A joined wait that ends in a refusal returns it and lets the dialog go;
/// one approved past its time is refused as expired, with its note, and kept
/// for nobody (#2058).
#[tokio::test]
async fn a_joined_dialog_that_ends_refused_or_too_late_is_let_go() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    for (case, approve, ttl, code) in [
        (
            "declined",
            false,
            Duration::from_secs(60),
            "import_approval_declined",
        ),
        (
            "too late",
            true,
            Duration::from_millis(1),
            "import_approval_expired",
        ),
    ] {
        let approvals = PostApprovals::with_ttl(directory.path(), ttl);
        let scripted = ScriptedApproval::held();
        let dialog = dialog_with(scripted.clone(), 1).await;
        let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
        approvals
            .hold_pending(
                &line.batch_id,
                binding_of(&line, "Synthetic preview"),
                dialog,
                native,
            )
            .unwrap();
        let Begin::Join(joined) = approvals.begin(&line.batch_id) else {
            panic!("{case}: joined");
        };
        scripted.answer(approve);
        let waited = joined.answer_within(Duration::from_secs(5)).await;
        assert!(waited.is_ok(), "{case}: answered");
        std::thread::sleep(Duration::from_millis(5));
        assert!(
            matches!(
                approvals.settle_join(&line.batch_id, waited),
                Joined::Refused(refused) if refused.as_str() == code
            ),
            "{case}"
        );
        assert!(!approvals.holds(&line.batch_id), "{case}: let go");
        if approve {
            assert_eq!(
                approvals.lapse_note(&line.batch_id).unwrap()["reason"],
                "approval_expired",
                "{case}"
            );
        }
    }
}

/// A taken approval has no kind, so a withdrawal of either kind reaches it:
/// revoked by the master tool's withdrawal, it can no longer be spent (#2058).
#[tokio::test]
async fn a_taken_approval_is_withdrawn_by_a_revocation_of_either_kind() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let binding = binding_of(&line, "Synthetic preview");
    let approvals = PostApprovals::new(directory.path());
    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(&line.batch_id, binding.clone(), request, native, answered)
        .unwrap();
    let (taken, _, _) = approvals
        .take_for_dispatch(&line.batch_id, &binding)
        .unwrap();
    approvals.revoke_of(
        crate::tally::approved_import::PostKind::Masters,
        &line.batch_id,
        "test_reset",
    );
    assert!(matches!(
        approvals.spend(&line.batch_id, taken.id()),
        Err(UnderLockRefusal::ApprovalRevoked)
    ));
}

/// A voucher dialog clicked while no call waits is withdrawn unredeemed only
/// as a voucher post: the master tool's withdrawal leaves it (#2058).
#[tokio::test]
async fn a_clicked_dialog_is_not_withdrawn_as_the_other_kind() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    approvals
        .hold_pending(
            &line.batch_id,
            binding_of(&line, "Synthetic preview"),
            approved_dialog(1).await,
            native,
        )
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !approvals.answered_for_test(&line.batch_id) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("clicked");
    approvals.revoke_unredeemed_of(
        crate::tally::approved_import::PostKind::Masters,
        &line.batch_id,
        "test_reset",
    );
    assert!(approvals.holds(&line.batch_id), "left as it is");
    approvals.revoke_unredeemed(&line.batch_id, "test_reset");
    assert!(
        !approvals.holds(&line.batch_id),
        "withdrawn as a voucher post"
    );
}

/// A declined dialog withdrawn before any call reads it leaves no note: only
/// an approval that was given lapses with one (#2058).
#[tokio::test]
async fn a_declined_dialog_withdrawn_leaves_no_note() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    hold_declined(&approvals, &line, &line.batch_id).await;
    approvals.revoke(&line.batch_id, "request_cancelled");
    assert!(!approvals.holds(&line.batch_id));
    assert_eq!(approvals.lapse_note(&line.batch_id), None);
}

/// A lapse note is named by the batch's parsed id, in the imports folder, and
/// says which batch lapsed and when it was approved, which is the click, not
/// the lapse. A batch id that is not a Bridge batch id gets no note (#2058).
#[tokio::test]
async fn a_lapse_note_is_named_by_the_parsed_id_and_holds_the_click() {
    const GIVEN: &str = "bridge-AAAAAAAA-0000-4000-8000-000000000587";
    const UNPREFIXED: &str = "aaaaaaaa-0000-4000-8000-000000000588";
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let approvals = PostApprovals::new(directory.path());
    let imports = directory.path().join("imports");
    let notes = || {
        std::fs::read_dir(&imports)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains("lapse"))
            .collect::<Vec<_>>()
    };

    let answered = answered_ago(
        Duration::ZERO,
        Some(Duration::from_secs(120)),
        Duration::ZERO,
    );
    let (request, _, native) = granted(&line, 1).await;
    approvals
        .hold_approved(
            GIVEN,
            binding_of(&line, "Synthetic preview"),
            request,
            native,
            answered,
        )
        .unwrap();
    approvals.revoke(GIVEN, "test_reset");
    assert_eq!(
        notes(),
        ["bridge-aaaaaaaa-0000-4000-8000-000000000587.approval_lapse.json"]
    );
    let note = approvals.lapse_note(GIVEN).unwrap();
    assert_eq!(note["batch_id"], GIVEN);
    assert_eq!(
        note["approved_at"],
        chrono::DateTime::<chrono::Utc>::from(answered.at_wall)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    );
    assert_ne!(note["approved_at"], note["lapsed_at"]);

    let (request, answered, native) = granted(&line, 1).await;
    approvals
        .hold_approved(
            UNPREFIXED,
            binding_of(&line, "Synthetic preview"),
            request,
            native,
            answered,
        )
        .unwrap();
    approvals.revoke(UNPREFIXED, "test_reset");
    assert_eq!(approvals.lapse_note(UNPREFIXED), None);
    assert_eq!(notes().len(), 1, "no note for an id without the prefix");
}

/// A ledger binding is the same whatever case the catalog gave its GUIDs in:
/// the catalog keeps each GUID as Tally sent it, and the approval binds it in
/// lowercase (#2058).
#[tokio::test]
async fn a_binding_reads_ledger_guids_in_either_case() {
    let directory = tempfile::tempdir().unwrap();
    let (_server, line) = held_line(directory.path());
    let names: Vec<String> = requested_ledger_names(&ImportPayload {
        company_guid: line.company_guid.clone(),
        vouchers: line.vouchers.clone(),
        amends_batch_id: None,
    })
    .into_iter()
    .collect();
    let bind = |xml: &str| {
        crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
            xml,
            "WR2 Unicode Lab",
            GUID,
        )
        .unwrap()
        .bind_selected(names.clone())
        .unwrap()
    };
    let observed = bind(&catalogue());
    let mut flipped_xml = catalogue();
    for (_, guid) in observed.pairs() {
        let flipped = if guid.bytes().any(|byte| byte.is_ascii_lowercase()) {
            guid.to_ascii_uppercase()
        } else {
            guid.to_ascii_lowercase()
        };
        flipped_xml = flipped_xml.replace(guid, &flipped);
    }
    let flipped = bind(&flipped_xml);
    assert!(
        observed
            .pairs()
            .zip(flipped.pairs())
            .all(|((_, kept), (_, other))| kept != other && kept.eq_ignore_ascii_case(other)),
        "the catalog keeps each GUID's case"
    );
    assert_eq!(
        ApprovalBinding::new(&line, "Synthetic preview", &observed, PreviewForm::Listed),
        ApprovalBinding::new(&line, "Synthetic preview", &flipped, PreviewForm::Listed)
    );
}
