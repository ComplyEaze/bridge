# ADR 0004: Keep Tally writes disabled behind a controlled sandbox

Status: accepted for the safety contract; transport dispatch is not yet
enabled.

**Amended 2026-09-21 (Deviation, 2026-09-08: #236).** The line above is
superseded in part: transport dispatch *is* enabled for one path,
`post_import`, which shipped without citing this ADR.
The text below is kept as written; read the **Amendment** at the end before
relying on it as a description of current behavior.

## Decision

Writes require an observed runtime capability, explicit operator opt-in, a
synthetic company during initial validation, backup guidance acknowledgement,
small batches, exact validation and preview commitments, approval evidence, a
durable idempotency reservation, parser-derived Tally counters, and a strict
company-bound read-after-write verification.

The first live write has a deliberately narrower rule. Before write capability
can honestly be recorded as observed, Bridge may prepare one sealed synthetic
ledger-canary *candidate* only after a fresh, GUID-bound company check and a
local fixture enrollment that records the operator's disposable-company and
backup acknowledgements. Candidate status is not general write authorization,
does not enable arbitrary payloads or batch writes, and never upgrades the
Capability Passport. Only a parser-derived import receipt together with the
exact, company-bound readback can create observed write evidence. Until then,
including after a timeout, support remains unknown.

The lifecycle is draft, validate, preview, approve, arm, send, parse, verify,
and then verified/partial/failed/outcome-unknown. A timeout or connection loss
after bytes may have been sent is outcome-unknown and is never retried
automatically. Bridge does not call an action rollback unless a compensating
Tally operation has been implemented and verified.

Wire bytes, canonical intended state, the import response, canonical readback
state, and identity coverage use distinct domain-separated commitments. Import
and readback evidence is opaque and parser-derived; callers cannot assert
counts, identity-presence booleans, or a payload hash as proof of observed Tally
state. Raw line-error text is reduced to ordered, domain-separated digests and
is never retained by the portable contract.

The first qualification profile is ledger-only, limited to create/alter, and
requires a RemoteID-bound preflight. Alter intent declares the exact before and
after state and no-op alters are rejected. A parsed receipt must match exact
create/alter counts (with zero deletes) before an exact applied verdict is
possible. A lost response remains outcome-unknown even when a later readback
matches before or after state; that observation may aid investigation but is
not promoted without import-result evidence. Automatic retry is always false.

## Consequences

The network-free contract can be reviewed and tested before dispatch is
introduced. It commits to private deterministic import bytes but exposes no
public byte getter or transport adapter, and every prepared write remains
ineligible for dispatch. Legacy durable rows created by the earlier
caller-attested recovery contract remain readable but cannot be promoted to a
success/recovery terminal state. A later migration must persist the opaque
derived commitments separately before runtime wiring is considered. Fixture
enrollment is local, explicit, and revocable; it stores only durable local
commitments and safe status. It is not proof that a company is disposable, is
not a Tally write, and is insufficient to arm a generic write path.

## Amendment — Deviation, 2026-09-08: #236

### What happened

On 2026-09-08, #236 (`e1ea3c86`) added `post_import`, which posts one saved
Journal to Tally over the XML gateway after a native operator approval. #238
(`ea6a4219`) added a desktop action that uses the same service. Neither change
cited this ADR or edited it. So from that date this ADR's status line ("transport
dispatch is not yet enabled") and its Consequences ("every prepared write
remains ineligible for dispatch") were false. This amendment records the
deviation. The owner chose to document it rather than withdraw the path. The
amendment changes no code.

The owner accepted #236's scope on 2026-09-08 as a "quiet-company" first
version: the approval tells the operator to pause other edits and imports and
to keep the company and Tally mode unchanged until Bridge finishes. Support
for concurrent external changes is open as #239.

### Scope of the dispatching path

Evidence base: master `4f050da`. Re-checked at `529bc12b` (for #572, #576, #577, #578 and
#579): the "What it can send", aiming and gates bullets, rows 2, 6, 12 and 14, and
follow-ups 3, 9, 10 and 12. The code diff since `4f050da` leaves the other rows accurate. Code paths are relative to `src-tauri/src/` unless another
root is shown (`packaging/`, `src-tauri/tests/`, `src-tauri/crates/`, `src-tauri/src/db/`).

- **Entry points.** The MCP tool `post_import` (`agent.rs`, `tool_payload`)
  and the desktop "post a saved Journal" action
  (`agent_desktop_journal.rs`, `DesktopJournalService::post`) both call
  `post_import_checked` (`agent_import_post.rs`).
- **What it can send.** Exactly one voucher per call, of type Journal (and,
  since the 2026-09-22 amendment below, Payment, Receipt or Contra through the
  MCP tool; the desktop action stays Journal-only), from a
  batch Bridge built and saved earlier under the `BatchV1` identity scheme.
  Enforced in `admit_saved_voucher_integrity` under a `PostScope`: one voucher,
  of an admitted type, amendments refused (`import_post_amendment_requires_file_import`). For a
  batch not yet dispatched, before any request to Tally, the post path reads
  the batch file Bridge persisted at build time
  (`Server::read_persisted_import_xml`: the leaf is not followed if it is a
  symlink, and it must be a regular, single-link file, owned by the current
  user on Unix, size-capped) and requires it to equal,
  byte for byte, the XML the journal record renders (#578). A difference
  refuses with `import_batch_changed`; a missing file refuses with
  `import_persisted_file_unavailable`. The native post re-renders the same
  vouchers from that record, differing only in a fresh private REMOTEID, so
  every accounting field it sends is one the check covered. This proves
  that the record and the saved file agree. It is not proof that Bridge
  wrote them, because anyone able to write both files in the private data
  directory can make them agree. The native approval, which renders the same
  record, remains the effective gate. Tally numbers the voucher
  (`require_native_numbering`). The rendered review must fit a native message
  box (`admit_fresh_saved_voucher`: at most 1,600 characters, 24 lines, and
  100 characters per line).
- **Nothing else answers the approval (#583).** Unit tests of this crate drive
  the whole post, through the `post_import` tool call to the simulated POST,
  by scripting the approval with `approved_import::test_seam`. It is compiled
  only under bare `#[cfg(test)]`; in every other build the approval is
  exactly the native dialog (`use confirm as approve`). No feature,
  environment variable or runtime flag enables it. `tests/approval_seam_gate.rs`
  holds the source, build configuration and workflows to that, and
  `scripts/check-no-test-seam.mjs` fails a build whose shipped executable
  holds the seam's marker. It runs as Tauri's `beforeBundleCommand`, in
  `package-mcpb.mjs`, and as required CI steps, with positive controls on the
  debug and release unit-test executables.
- **What it cannot send.** Masters, voucher types other than Journal, Payment,
  Receipt and Contra, multi-voucher batches, alters and deletes. No
  caller-supplied XML reaches the gateway: the request is re-rendered from the
  saved batch (`render_native_voucher_xml`, `agent_import.rs`).
- **How the write is aimed.** The import request names the company only by
  name, through `SVCURRENTCOMPANY` (`render_import_envelope`,
  `agent_import.rs`). It carries no GUID. TALLY_PROTOCOL_REFERENCE §9.11d
  records that a mismatched name was observed to post into whichever company
  Tally had loaded, reporting CREATED=1 and no error. On this path, what stands
  in for aiming is the in-queue recheck: the GUID-bound company identity,
  last checked immediately before the POST, and, earlier in the same queued
  operation, a unique name among the loaded companies, trimmed and compared
  ignoring ASCII case (`post_approved_import`; `require_unique_company_scope`,
  `tally/approved_import.rs`). That recheck, plus the quiet-company assumption,
  is what keeps the write aimed. A change in the gap between the recheck and
  the POST is not prevented: for example, the company being renamed so that
  the request's name no longer matches it. (§9.11d: a name that did not match
  the loaded company was observed to post into it, while a named company that
  exists but is not loaded was observed to fail closed.) The
  GUID-bound readback would then report the voucher as not found, giving
  `reconciliation_required`. The misdirected voucher would stay in the other
  company, with no rollback, and reconciliation reads only the intended company.
  Nor can Bridge delete it over XML: see row 14 and #579.
- **Gates.** For the CLI, `BRIDGE_AGENT_ENABLE_WRITES=true`, otherwise
  `import_posting_disabled` (`agent.rs`) and the tool is absent from discovery
  (`agent_catalog.rs`). In the MCPB, the "Allow Journal posting" setting (renamed "Allow voucher posting (Journal, Payment, Receipt, Contra)" by the 2026-09-22 amendment)
  defaulted to **on** from #236 and defaults to **off** since #577
  (`packaging/mcpb/manifest.json`, `enable_writes`). The
  desktop service sets `writes_enabled: true` unconditionally
  (`agent_desktop_journal.rs`, `Settings::for_desktop_journal`). The
  environment flag gates only the MCP tool. A server run with
  `BRIDGE_AGENT_ENABLE_IMPORT=true` and writes off still builds Journals
  (`agent.rs`), and the MCPB sets that flag unconditionally
  (`packaging/mcpb/manifest.json`, `mcp_config.env`) and no data directory.
  So a default MCPB install prepares Journals, with posting off, into the
  default data directory, which the desktop also uses when its own environment
  names no other; the desktop can post them. Default-off removes the model's
  `post_import`, not posting: the desktop's pick-then-post flow and the
  native approval (the enforced gate) still stand between it and Tally. An install from before #577 may still have "on" saved
  (`docs/agent/INSTALL.md`).
- **A separate, non-shipping dispatch path.** `TallyRuntime::post_lab_import`
  (`tally/runtime.rs`) posts XML without approval or the journal. It is
  compiled only with the `lab-writes` Cargo feature, which no CI workflow
  enables (`tests/lab_writes_ci_gate.rs`). At runtime it also requires
  `BRIDGE_LAB_WRITES=1`, port 9001 and a matching target and deny-list GUID
  set, but not `BRIDGE_AGENT_ENABLE_WRITES`. It posts masters and
  multi-voucher batches. The CI gate test scans only `.github/workflows`. The
  lab path is outside this amendment's map. It is noted so that "one
  dispatching path" is not read as "one dispatch call site".

### Clause-by-clause map

"Met" means the code enforces the clause on the path above. "Partly" and
"Not met" name exactly what is missing. The map describes code. The only live
evidence is #236's own report that a desktop build posted a
human-approved synthetic Journal and reconciled it without a resend. That
report was not re-run for this amendment. #236 records live posts only through
the desktop caller. It states that interactive Windows approval and live
Gold/Education posting were untested.

| # | ADR 0004 requirement | Status | How #236 meets it, or what is missing |
|---|---|---|---|
| 1 | Observed runtime capability | Partly | `qualified_import_profile` (`agent_import.rs`) requires freshly observed TallyPrime in Licensed or Education mode, with `ProductAndMode` Supported/Observed. This is product/mode capability, not observed *write* capability: nothing requires a prior observed write, and the Capability Passport is neither read nor upgraded. |
| 2 | Explicit operator opt-in | Partly | The CLI is opt-in (above). The MCPB exposed posting to the model by default until #577 made "Allow Journal posting" (now "Allow voucher posting …") off by default (an earlier install may still have "on" saved); with it on, the per-post native approval (row 7) is the only further opt-in. Journals the MCPB prepares with posting off can still be posted from the desktop (see Gates). In the desktop, pick, review, then post (`commands.rs`: `desktop_pick_journal_for_review`, `desktop_post_reviewed_journal`) is a UI convention: the post IPC takes a batch id, digest and company GUID from the webview and is not bound to an earlier pick. The native dialog is the enforcing gate there too. |
| 3 | Synthetic company during initial validation | Not met | Nothing restricts posting to a synthetic or enrolled company. Any company that passes identity admission is eligible. |
| 4 | Backup guidance acknowledgement | Not met | The approval preview (`admit_fresh_saved_voucher`) and dialog (`tally/approved_import.rs`, `show_review`) contain no backup guidance and record no acknowledgement. |
| 5 | Small batches | Met | Exactly one voucher per call (`admit_saved_voucher_integrity`), under a review-size cap. Stricter than the ADR requires. |
| 6 | Exact validation and preview commitments | Partly | Validation is exact. Before approval, the saved batch is re-hashed and compared byte for byte with the saved file (#578), and the company tuple, the date against `BOOKSFROM`, duplicate absence, and every ledger (exact match, bound by identity through `bind_selected`) are checked. After approval, inside the endpoint queue, the company identity and unique name scope, the date against the observed mode's boundary, ledger identity and duplicate absence are checked again (`post_approved_import`, `recheck_import_admission`), and for a Payment, Receipt or Contra every leg's cash/bank classification, both before approval and in the queue (2026-09-22 amendment); `BOOKSFROM` is not. The preview is rendered from the same saved batch, and `ApprovedImport` carries the XML rendered before approval (the operator sees the preview, not the XML). But the preview text is not committed: no digest of what the operator saw is persisted. |
| 7 | Approval evidence | Partly | Approval runs in a separate native-dialog subprocess, so the model never supplies an approval boolean (`approved_import.rs`: `confirm`, `run_confirmation`). Decline and a 120 s timeout both refuse. On Windows only `IDYES` counts, but interactive Windows approval is untested (#236). No approval record is written: the durable intent (row 8) implies approval but carries no approval time or preview digest. |
| 8 | Durable idempotency reservation | Met, by a different mechanism | Before the POST, `StatusRecord::dispatch_native` is appended and `sync_data`-flushed to `agent-import-ledger.jsonl`, under the admission lock, after a check that the batch was not already dispatched or changed (`post_import_checked`, the `before_dispatch` closure). A cross-process lease covers intent, the POST, the response append and readback (`endpoint_coordination::acquire`). Since #1584 each lease, and each per-send wire lock, is a set of lock files taken all or none: on Windows one under AppData and one under the user profile, because a packaged process's new AppData files go to its package's private folder; elsewhere one. A dispatched batch is only ever reconciled, never re-sent. This is not the `tally_import_idempotency_state` or outbox tables of migration `0003_tally_safe_writes.sql`, which `post_import` does not use. |
| 9 | Parser-derived Tally counters | Met | `parse_import_outcome` (`bridge-tally-protocol`, `import_outcome.rs`). A clean response requires every counter to be reported, and exactly created 1, altered 0, deleted 0, with zero ignored, errors, cancelled, exceptions and line errors (`is_clean_success_for(1, 0, 0)`), and an application status other than failure (`import_outcome_is_clean`). |
| 10 | Strict company-bound read-after-write verification | Met, for detection | Readback is mandatory (`verify_import_after_current_dispatch`). It is bound to the verified company GUID and compares accounting entries, not the response. `posted_verified` requires both a clean response and a verified readback (`finalize_current_dispatch`). It detects a write that did not land in the intended company, but it cannot prevent one or find where it went (see "How the write is aimed"). |
| 11 | First-write canary rule: one sealed synthetic ledger-canary candidate, fixture enrollment with disposable-company and backup acknowledgements, no Passport upgrade | Not met | The first dispatched write was a Journal, not a ledger canary. `post_import` does not consult the write-fixture enrollment (`commands.rs`, `enroll_tally_write_fixture`), which exists but gates nothing on this path. The one part that holds: no Passport upgrade. |
| 12 | Lifecycle, outcome-unknown after bytes may have been sent, no automatic retry, no rollback | Met, with different terminal names | draft (`build_import_xml`) → validate → preview → approve (native) → arm (lease plus durable intent) → send (`ReadRetryPolicy::SINGLE_ATTEMPT`) → parse → verify. Terminal states are `posted_verified` and `reconciliation_required`. The ADR's separate `partial` and `failed` verdicts are folded into `reconciliation_required`. An error from `post_approved_import` maps to `import_dispatch_outcome_unknown`, except its fourteen named admission refusals (`import_bank_classification_changed` and `import_post_admission_inconsistent` since the 2026-09-22 amendment, `post_company_scope_changed` and `post_company_scope_unconfirmed` since #574, `import_multi_currency_unsupported` and `import_base_currency_undetermined` since #551, `post_masters_moved` and `post_masters_unconfirmed` since #239, `post_catalogue_unreadable` since #641, for a queue catalogue re-read that does not parse as the target's catalogue, whose `cause` names why, and `group_export_invalid` since #717, for a queue group re-read that does not parse, whose `cause` is the one the read before approval names) and an in-queue unobserved product/mode boundary, which keep their own codes (the latter `financial_read_profile_unqualified`), including errors *before* the intent was recorded, where `attempt_recorded: false` says no attempt exists. Since #656, any other failure inside the queue before the intent (a queue read failing in transport, by pair drift, at an identity bracket or to parse) refuses as `post_queue_read_failed`, with a data-free `cause` where the failure has a typed one. The runtime's general overrides still apply there, whatever the operation: a withdrawn call reports `request_cancelled`, and an Education switch caught at a read's identity bracket reports `window_part_boundary_unsupported_in_education`. The catch-all still covers failures outside that block: queue admission before its first read (lease, session, circuit, deadline), a cancellation part-way through it, and everything from `before_dispatch` onwards. The checks made under the admission lock just before the intent append keep their own codes since #711 (`import_batch_not_found`, `import_already_attempted`, `import_remote_id_reused`, `import_batch_changed`), as does an approval that can no longer be spent there since #791 (`import_approval_revoked`): nothing is recorded or sent by this post, and `attempt_recorded` reports what the journal shows. The catch-all still covers taking that lock and reading the journal under it, the append itself and everything after it. Failures earlier in `post_import_checked` keep their own codes. Current-dispatch responses carry `resent: false` and `automatic_retry: false`, and reconciliation responses carry `resent: false`, but `reconciliation_failure_payload` carries neither. No code path re-sends. No rollback is claimed or implemented. Since #582 the REMOTEID a native post sends is recorded in its dispatch intent before the POST, and a native post was deleted by it live (#579); no delete or rollback tool exists. |
| 13 | Domain-separated commitments for wire bytes, canonical intended state, import response, canonical readback state and identity coverage; opaque parser-derived evidence; line-error text reduced to digests | Partly | Import response: the parser's `response_sha256` is domain-separated (`import_outcome.rs`, `domain_sha256`) and is stored inside `DispatchResponse.outcome`. Line errors: kept only as ordered domain-separated digests. Counts: parser-derived only, so a caller cannot assert them. Wire bytes: `DispatchResponse.request_sha256` and `response_sha256` are plain SHA-256 over the wire bytes, not domain-separated. Canonical intended state: the batch `sha256` is plain SHA-256 over the rendered XML. Canonical readback state: only the read evidence's response digest exists. Identity coverage: no commitment exists. |
| 14 | First qualification profile: ledger-only create/alter, RemoteID-bound preflight, exact counts, a lost response stays unknown | Partly | Counts are exact (row 9). A lost response is never promoted: without a clean persisted response, the verdict stays `reconciliation_required` even if a later readback matches (`finalize_current_dispatch`, `finalize_previous_attempt_reconciliation`). But the profile is voucher create, not ledger create/alter. The preflight is not RemoteID-bound. Each post uses a fresh random `REMOTEID`, so a public file's REMOTEID is never upserted. Since the batch-posting slice A, a `REMOTEID` any dispatch intent in the journal already records is refused as `import_remote_id_reused` before any Tally request, and checked again under the exclusive lock as the intent is written (a match there refuses as `import_remote_id_reused` since #711, with no intent and no POST). The journal does not refuse, on read, an intent whose `REMOTEID` another already carries: that would stop every batch's reads. So a journal already holding one twice (a restored old copy, say) reads normally and is not flagged; what holds is that no post sends a `REMOTEID` any intent records. Tally may have seen any recorded `REMOTEID`, and a resend with a changed payload undoes a person's cancel or delete (protocol reference §9.3). A voucher export shows Tally's own GUID as its REMOTEID, and a delete keyed by that GUID was refused in the 21-Sep lab ("Voucher does not exist!"). Since #582 the REMOTEID each native post sends is recorded in its dispatch intent before the POST, and a delete by that recorded value succeeded live (#579); no delete or locate tool exists yet. Duplicate absence is checked over the batch's date window, by the `[BRIDGE:…]` narration attribution or an accounting-content fingerprint (`verify_batch`, `agent_import_verification.rs`), twice, inside the queue (`require_absent_verification_result`, `recheck_import_admission`). |
| 15 | Consequences: private deterministic import bytes; no public byte getter or transport adapter; every prepared write ineligible for dispatch; legacy caller-attested rows not promotable; a migration persisting opaque derived commitments before runtime wiring; fixture enrollment local, explicit, revocable | Partly | No public byte getter: `ApprovedImport::xml` is `pub(super)`. Not met: the native bytes are not deterministic (a fresh `Uuid::new_v4()` REMOTEID on each render). Not met: a transport path now exists (`post_approved_import`), and prepared Journals are eligible for dispatch. Not met: no migration preceded the wiring; the path persists to the JSONL journal instead. Not applicable: the legacy caller-attested rows belong to the database contract, which this path does not use. Fixture enrollment is local, explicit and revocable, and irrelevant to this path (row 11). |

### Follow-ups

These are listed and not fixed here. Each one is either an implementation change,
or an owner decision to amend the requirement instead:

1. **Synthetic-company and canary gating (rows 3, 11).** Either require write-fixture enrollment
   before `post_import`, or record the owner's decision that a single
   human-approved Journal on any admitted company replaces the canary rule.
2. **Backup acknowledgement (row 4)** in the approval, or an explicit decision to drop it.
3. **Default opt-in (row 2).** The MCPB default of posting-on is resolved by #577 (now off),
   except for installs that kept an earlier saved "on". Open: the desktop service's
   unconditional `writes_enabled`, which can post Journals the MCPB prepared with posting off.
4. **Approval evidence (rows 6, 7).** Persist a digest of the approved preview, and the approval
   time, in the dispatch intent.
5. **Domain-separated request and response commitments (row 13).**
6. **Three write contracts.** The migration `0003` outbox and idempotency tables, the
   canary reservation, dispatch-attempt and final-verdict tables of migrations `0015`–`0021`
   (`db/tally_mirror.rs`), and the `agent-import-ledger.jsonl` journal. Only the journal has a
   runtime caller. Decide which one is authoritative, and retire or connect the others.
   2026-10-12: the Rust code for migration `0003` (`db/tally_write_store.rs`) had no runtime
   caller since it was added, and was removed. Migration `0003` still creates its tables, which
   now have no reader or writer, including the legacy rows the Consequences section says remain
   readable. Connecting `0003` later means restoring that code from history. Which contract is
   authoritative stays open.
   2026-10-12: the repository methods for the canary tables of migrations `0015`–`0021` had
   no caller since #139 removed the canary coordinator, and were removed. The tables remain,
   with no reader or writer. Row 11 stays Not met and follow-up 1 is unchanged; which contract
   is authoritative stays open.
7. **Write capability in the Passport (row 1).** Decide whether a verified post
   should become observed write evidence, and under what rule.
8. **Concurrent external changes, #239. Narrowed.** Tally offers no conditional import, so
   nothing binds a POST to the masters Bridge checked. The queue now reads every loaded company's
   change marks as its binding reads begin (just before the catalogue re-read) and compares the
   target's master mark (`ALTMSTID`) with the one in the aim snapshot sent last before the POST;
   any change refuses with `post_masters_moved` (`post_masters_unconfirmed` if the comparison
   cannot be made), before the intent. A ledger rename made through the gateway is measured to move
   `ALTMSTID` by 1, and master creates move it too (TALLY_PROTOCOL_REFERENCE §11c.5, §10); only
   gateway changes were measured (§11c.4). Not yet measured: a regroup, an edit made in Tally's own
   screens (the likelier concurrent writer), and whether posting a voucher moves `ALTMSTID` (if it
   does, a busy book refuses more often; it fails closed). A change that does not move the mark is
   not caught. Any change that does refuses, including unrelated ones; the operator re-runs.
   Since bridge#724 the span starts earlier: before approval the post reads the target's master
   mark, then every voucher type's voucher numbering, and admits only voucher types that read
   Automatic with the series' sub-method `Auto Retain` (an Automatic type set to "Renumber
   Vouchers" was seen to change numbers already in the book when a voucher with an earlier date
   was entered by hand, and again when a voucher with an earlier date was sent by import without
   a number, where the import's answer read CREATED 1, ALTERED 0 and no voucher's AlterID
   moved, on one book, TallyPrime 7.1 Silver, where a file of two Receipts, a Receipt that
   carried a number and one Journal imported without a number were measured too
   (TALLY_PROTOCOL_REFERENCE §9.8); a file of more than two vouchers, a mixed file, a Journal
   that carries a number, Payment and Contra, Gold, other releases and ComplyEaze Bridge's own
   post are not measured, and an absent or
   unrecognised sub-method refuses too); the queue then compares
   that mark with the one its binding reads begin with, so any
   master saved during the approval wait, a voucher type included, refuses as `post_masters_moved`
   (each of thirteen saves of a voucher type's screen in Tally moved the mark by 2: nine of a
   type holding no vouchers, and two in each of the two runs of 13 October 2026 on a type holding
   vouchers, all on one synthetic book, TallyPrime 7.1 Silver). During the approval wait, a ledger renamed and a new one created under
   its old name is refused by the catalogue binding's (name, GUID) check (`import_masters_changed`).
   Between build and post, which can be days apart, the build now records each named ledger with
   the GUID its catalogue read bound it to. Before approval, a post refuses any ledger that now
   resolves to another GUID (`import_masters_changed_since_build`, naming it). A batch saved
   before that record existed refuses with `import_batch_predates_ledger_binding` and must be
   rebuilt. The record is trusted local state, as in follow-up 10: its hash covers the rendered
   file, not these GUIDs. Open: the one round trip from the aim snapshot to the POST, and a check
   after the POST.
9. **Aiming by name (scope, "How the write is aimed"), #574. Narrowed.** Live on licensed 7.1
   Silver (2026-09-21/22): a name matching no loaded company fails closed over the gateway
   whichever company is selected; a rename between build and post is refused at admission; a
   post into another company lacking one of the voucher's ledgers is rejected by Tally. What
   remains is a rename, in the moments before the POST, to another loaded company's exact name
   whose ledgers all overlap. The queue now reads every loaded company's change marks as its last
   Tally request before the POST and refuses unless exactly one company has the target's GUID
   and name and none shares its name (`post_company_scope_changed`, or
   `post_company_scope_unconfirmed` if that read fails). It reads them again right after the
   POST, once its response is journaled, and reports which companies' voucher marks moved
   (`post_location` in the result), with the target's own step against Tally's `CREATED`
   (`target_voucher_step`). Each gateway create, alter or cancel moves the mark by one (protocol
   reference §11c.5), so a larger step means either the post itself altered or cancelled
   vouchers, or another voucher in the target changed meanwhile; the step alone cannot say
   which. Screen edits were also seen to move it by one each (PARTIAL), and a change
   that leaves the mark still is not ruled out, so a matching step does not prove that nothing
   else changed. A multi-voucher import stepped by its count in lab scripts (PARTIAL); through
   Bridge's own post path that is UNVERIFIED, and a batch post must measure it before gating on
   it. The step is reported only: a single post stands on its readback. This flags a possibly
   misdirected post; concurrent writers on a shared book can make it ambiguous, and it cannot prevent one, because Tally cannot bind an
   import to a GUID. The interval between that snapshot and the POST, local work only, stays accepted with
   #239. Locating the voucher inside another company, and removing it, are not built.
10. **Batch record integrity (scope, "What it can send"), #575. Resolved by #578.** The post
    path now re-checks the saved file's bytes, as the desktop review already did, and both use one
    reader. Residual, by decision: the record and file are trusted local state against anyone who
    can write both in the private data directory; the native approval is the gate for that case.
11. **Test the call-time refusal.** No test references `import_posting_disabled` (`agent.rs`); only
    the tool's absence from discovery is tested.
12. **Record the REMOTEID a native post sends, #579. Resolved by #582.** The dispatch intent
    records it before the POST, and a native post was deleted by it live (#579, 2026-09-22).
    Open: a delete or locate tool built on it, under the requirements listed on #579.
13. **Multi-currency books, #551.** A voucher's amounts are plain base-currency figures, and a
    foreign-currency ledger's balance can read as a plain amount too, so only the ledger's own
    currency tells them apart. Among several Currency masters, only the outstandings reads
    identify the base (bridge#551, TALLY_PROTOCOL_REFERENCE §9.10a.2); the write path does not
    compare a leg's currency with it yet. Until it does, every post reads the company's Currency
    masters before approval and again inside the queue, in the same identity brackets as the catalogue, and is
    refused unless there is exactly one (`import_multi_currency_unsupported`, naming the masters
    seen, or `import_base_currency_undetermined` when the response parses to no master or does not
    parse, as a master without a name does not). A transport failure of that read is reported as any failed read
    before approval, and as `post_queue_read_failed` with `attempt_recorded: false` in the
    queue (#656), as for the catalogue re-read. That a one-master book holds every ledger in the base is
    an inference, not a measurement (TALLY_PROTOCOL_REFERENCE §8.2d).
    A master added during the few requests between the queue's read and the POST is not caught,
    the same window as the catalogue re-read (#239). This refuses every post
    into a book that defines a second currency, even one whose legs are all in the base. When
    the write path uses the identified base, each leg's own `CURRENCYNAME` is compared with it instead.
14. **Amendments can overwrite work done in Tally, #239. Named, not closed.** An amendment
    (`amends_batch_id`) is refused unless each voucher it alters is still in the book as a build of
    that batch wrote it, in these fields only: the date, a bank voucher's effective date when Tally
    returns one, the voucher type, the voucher number when the batch set one, each entry's ledger,
    amount and side, and the narration. Two gaps remain, and each needs its own fix:
    - **Fields not compared.** A voucher's reference, its bill-wise and cost-centre allocations,
      and which ledger Tally records as its party are not fetched by the verification read, so the
      field comparison cannot see an edit to them. An in-place alteration replaces a
      voucher's entries rather than merging them (TALLY_PROTOCOL_REFERENCE §9.3, measured over the
      gateway), and an amendment's entries carry no allocations, so allocations made in Tally,
      including those Bridge's own build advice asks for after a Payment or Receipt import, are
      expected to be lost. That loss, and what happens to a reference, are not measured directly.
      Since #239's baseline change, the build also admits a voucher only when its `ALTERID` equals
      one Bridge recorded the first time it verified a build the book still matches; otherwise it
      refuses (`voucher_altered_since_verified`, or `voucher_never_verified` when no such build has
      a record). A voucher's `ALTERID` advances on every alteration (§9.3, measured over the
      gateway; an edit in Tally's own screens is not yet measured), so equality with any recorded
      value means nothing has altered the voucher since that reading. The values are kept beside the
      proof, not in the journal: in `<batch>.baseline.json` as builds before #911 wrote it (rewritten
      as it grew), and from #911 in one file per verification that adds a voucher,
      `<batch>.baseline.<n>.json`, written once and never replaced. That catches an edit to any field made after the first verification,
      on the premise above. An edit made between the import and the first
      verification becomes part of the baseline and is not caught; every amendable batch was imported
      by hand, since a batch Bridge posted cannot be amended, so the build asks for a verify right
      after each import. Batches verified before this change have no record; their first
      verification after it becomes the baseline, so an edit made before that is not caught for
      them. The refusal says so plainly: "Verifying now records this voucher exactly as it stands
      in Tally, including any changes made since Bridge built it. Check the voucher in Tally first;
      if someone has edited it, correct it there instead of amending." Any alteration refuses,
      including one that is not a content edit (for example a bank
      reconciliation date set in Tally), which is the right answer when the amendment would
      replace the voucher's entries.
    - **The build-to-import window.** The comparison runs when the amendment is built. The import
      is done by hand through Tally's Import menu, and Bridge refuses to post an amendment
      (`import_post_amendment_requires_file_import`), so nothing re-checks the vouchers just before
      they are altered, and an edit made in between is overwritten without warning. Only Bridge
      posting amendments through its own queue, with the check run last before the POST as the
      #574 aim check is, would close this gap.

    The build result's warnings and next step, the tool and schema descriptions, and the refusal
    text state these limits and ask for a prompt import.

## Amendment — owner decision, 2026-09-22: direct voucher posting

`post_import` may post one voucher of type **Journal, Payment, Receipt or
Contra**. Every safeguard of the Journal path applies to all four:

- one voucher per call from a batch Bridge built and saved;
- the saved file equal to its record (#578);
- a fresh REMOTEID recorded before dispatch (#582);
- complete identity admission, re-checked inside the endpoint queue
  before the POST (#574);
- each named ledger bound to its GUID at build, and checked against it before
  approval (#239, follow-up 8);
- a company with exactly one Currency master, checked before approval and
  again inside the queue (#551, follow-up 13);
- the native approval;
- a single attempt with no automatic retry;
- parser-derived counters requiring a clean create;
- mandatory company-bound readback.

Payment, Receipt and Contra add one requirement. Every leg is classified
again, by the same rules the build applied (`cash_bank_refusals`), from the
ledgers' current parents (the catalogue) and a fresh read of the group
collection: once before approval, and again after approval inside the queued
operation, where the group read sits beside the catalogue read in the same
identity brackets. If any leg no longer passes, the post is refused before any
import request and before any dispatch intent (`import_bank_classification_changed`).
A ledger a bank cash answer named as cash in hand is held to Cash-in-Hand at the
same two points (#815): the build records it, and a post refuses with
`cash_ledger_not_cash_in_hand` when it now reaches another group. The leg
classification cannot see that move, since a cash ledger under Bank Accounts is
still money. A batch recorded before that record refuses with
`import_batch_predates_cash_ledger_record` and is rebuilt. Releases 0.3.0 to 0.4.2 read
neither this record nor the bill-wise one below, so a saved batch carries its ledger binding
under a name they do not read: they refuse it as `import_batch_predates_ledger_binding`
rather than post it without those checks. A ledger that keeps bills in
Tally takes an entry On Account when the voucher carries no bill allocation, so the build
reads each named ledger's `ISBILLWISEON` from the same ledger-list read it already makes
(§12a.15), refuses until each such party is approved, and records the approved ledgers; the
post and the queue admission read the flag again and refuse `import_bill_wise_changed` for a
ledger that became bill-wise since. A batch recorded before that record refuses with
`import_batch_predates_bill_wise_record` and is rebuilt. The approval is the assistant's word,
not proof that a person said yes; the native dialog marks each approved ledger On Account from
the build's record, on each of its entries for one voucher and on its totals line for a batch
(#1234).
The queued re-read is not the last request before the POST: the mode and
company re-admission and the two duplicate-absence reads follow it, because
duplicate absence stays the final source check. A regroup in Tally during those
few requests is refused by the master-mark comparison (follow-up 8) only if it moves
the company's `ALTMSTID`, which is not yet measured for a regroup; until then the
quiet-company assumption (#239) covers it. The catalogue binding alone cannot see
this: it compares each ledger's name and GUID, not its parent, so a ledger or a
group re-parented after the build would otherwise go unnoticed. A bank voucher
without its group read, or a Journal with one, is refused as a wiring fault
(`import_post_admission_inconsistent`).

The approval names the type in its first line ("Create ONE Payment in …") and
states which side had to be bank or cash; the dialog title and button are
type-neutral ("approve one voucher", "Post voucher", or for a batch "approve N
vouchers", "Post N vouchers", #746). A Journal carries no group
request. (Since #574 every post, a Journal included, also reads the all-company
marks last before the POST and once after it.) Known limits of the preview:
it lists entries in the saved order while the posted XML puts debits first, and
it does not say which ledger becomes the voucher's party (Tally 7.1 Silver read
the bank ledger back as the party on Payments and Receipts). A preview over the
native dialog's caps (24 lines, 100 characters a line, 1,600 characters) is
refused, never truncated; a bank voucher fits at most six entries (an
assistant's post, the route a bank voucher takes, adds the line that says when
the post happens; a text without that line fits seven). A preview that
carries both the On Account sentence and the line about a ledger name ending
in a line break holds one entry fewer (#626). A
one-voucher preview ends with the voucher's own text: its reference and
narration are the last two lines, quoted as they will be posted, under a line
saying that no line below it is an entry, a total or an instruction, and the
date line says where they are. Every line the preview writes itself, the On
Account sentence included, stands above that line (#1234). A narration whose
quoted line would pass 100 characters is shown instead in numbered parts, each
quoted on its own line and split only at a space, so that joined in order they
are the posted text; the line above the heading, which the preview writes
itself, counts the parts, and the date line then says the voucher's own text
is below the dashes. Such a narration is refused, never cut, when no space
splits it into parts that fit, or when it holds a run of dashes or a number in
brackets (the shapes of the heading and of a part's label). A reference is
never split: one too long for its line is refused as before, since nothing
reads a posted reference back. Each part past the first, and the counting
line, take a line the entries could otherwise use. The review dialog of a
posted voucher shows its narration the same way, after every line it writes
itself, under the same heading, so a voucher posted with a long narration can
still be acknowledged (#1535).

**Scope.** The desktop "post a saved Journal" action stays Journal-only
(`PostScope::JournalOnly`); its review was built for one Journal. So does the
desktop's read-only reconcile: a bank voucher posted from the assistant is
reconciled through `verify_import` or `post_import` with the same batch, not from
the desktop. The MCPB
setting is renamed "Allow voucher posting (Journal, Payment, Receipt, Contra)"
and still defaults to **off** (#577). Rows 5, 6, 12 and 14 of the map extend to
these types unchanged; row 6 gains the classification recheck, and row 12's
named admission refusals gain `import_bank_classification_changed` and
`import_post_admission_inconsistent`. On the MCP path, a batch that is not one
voucher of an admitted type now refuses with `import_post_requires_one_voucher`
(previously `import_post_requires_one_journal`, which the desktop path keeps). Follow-ups
1–4 stay accepted-open for all four types, as for Journals. Multi-entry bank
vouchers post only as far as the build admits them (bridge#466).

**Evidence.** Bridge-built two-entry Payment, Receipt and Contra files imported
and verified on licensed TallyPrime 7.1 Gold, 2026-09-10 (reference §9.13); a
Bridge-built three-entry Receipt imported over the gateway and verified
`posted_verified` on licensed 7.1 Silver, 2026-09-22 (#466); a native Journal
post deleted by its recorded REMOTEID (#579, live-qualification comment of
2026-09-22). A native post of a Payment,
Receipt or Contra has not yet been observed live. The code paths are covered by
simulator tests through the `post_import` tool call (#583 seam), including a
ledger and, separately, a group re-parented after approval.

## Amendment — 2026-09-23: concurrent writers (#239)

**What Tally gives.** Tally offers no conditional import: nothing binds a POST to a company GUID,
a master version or an `ALTERID`, and an import succeeds by name whatever changed since Bridge
looked. There is no mutation-time witness either. So Bridge can only check before the POST and
read after it; it cannot make the two atomic. One policy applies to every edition, with no Gold
gate (owner, 21 September): what matters is a second writer, not the licence tier.

**What is checked before anything is sent.** Each refuses before a post's dispatch intent, or, for an amendment, before its file is written, so nothing is posted.

| Check | Where | Evidence |
|---|---|---|
| The target company's name and GUID, on the last Tally request before the POST | #574, follow-up 9 | Simulator; the multi-company snapshot shape is measured, not captured |
| Exactly one Currency master | #613, follow-up 13 | Live: refused before approval on a two-master synthetic book, 2026-09-23 (#613, live-check comment) |
| The target's master AlterID (`ALTMSTID`) unchanged from just before the queue's catalogue re-read to that last request | #615, follow-up 8 | Simulator; a gateway rename moves `ALTMSTID` (§11c.5) |
| Each ledger's (name, GUID) unchanged from the build to the approval and on to the queue | #616, follow-up 8 | Simulator |
| An amendment's vouchers unchanged since Bridge first verified them, by fields and by `ALTERID`, at build (Bridge never posts an amendment) | #620, follow-up 14 | Simulator; a gateway alteration advances `ALTERID` (§9.3) |

**The windows that remain.** Each is named where an operator or an agent reads it.
1. **Between the last request and the POST.** Only local work runs there: the recheck and the
   durable intent. A change made in Tally during it is not seen before the POST; it is posted
   into, and only the check after the POST (window 3) can flag it.
2. **Changes that do not move `ALTMSTID`.** Whether a regroup, or any edit made in Tally's own
   screens rather than through the gateway, moves the mark is not yet measured. A change that
   does not move it is missed by the check in the queue and by the check after the POST alike.
3. **After the POST.** The readback compares ledgers by name, and a posted voucher's ledger lines
   carry no ledger GUID over XML (measured 2026-09-23 on one Bridge-posted Journal; #239,
   R-2 measurement comment). So unless the target's master mark is proven unmoved between the
   snapshot before the POST and the one after it, Bridge reads the ledger catalogue again and
   resolves each approved ledger's name to its GUID. A snapshot after the POST that is lost or
   unreadable counts as moved. If any ledger now resolves to another GUID
   (`masters_after_post: posted_under_changed_masters`), or the check cannot be completed
   (`masters_after_post_unconfirmed`), the post is reported `reconciliation_required`, never
   `posted_verified`, with a message that the voucher is in Tally, should be reviewed there, and
   must not be rebuilt. A ledger renamed after the POST that gives its approved name back to its
   approved GUID cannot be told apart from the one posted into. The per-voucher readback status
   still says what the name comparison found; only the dispatch state carries the doubt.

   The check is recorded beside the batch's proof, without a lock. Before anything can be sent,
   Bridge marks it pending, and refuses the post if that mark cannot be written; after the POST,
   the verdict replaces the mark. A crash before the check finishes, a check that cannot read the
   catalogue, a cancel during it, or a verdict that cannot be written leaves the mark pending,
   which every later `verify_import` or reconcile reads as a doubt. The first of those that finds
   the vouchers finishes the check, against the ledger identities recorded at build (#616), and
   records its verdict. An observed doubt is also written to a file of its own that nothing
   removes or replaces (since #911 it is written once, and a later doubt keeps the first), and readers check it first, so no later verdict,
   pending mark or race can clear it; the readback compares by name and cannot either. It stays even after a person
   corrects the voucher in Tally, and while a doubt or a pending check stands, the batch is no
   baseline for an amendment. Bridge has no way to clear it. Follow-up: an explicit operator
   acknowledgement through the native approval dialog ("I reviewed this voucher in Tally"),
   recording who and when; never a clear an agent can call.

   Residuals, stated rather than closed:
   - a pending check finished by a later readback, perhaps days later, lengthens the window in
     which a ledger swapped away and back goes unseen;
   - the pending mark is renamed into place and its directory is not synced, so a power loss can
     lose it, or a doubt file, whose dispatch record survived, and the batch then reads as its
     remaining record says, or as one dispatched before these records existed. Since #911 a
     finished verdict and a doubt are each written once to a file of their own
     (`*.masters_verdict.json`, `*.masters_doubt.json`), never replaced, and their directory is
     synced; one that exists but cannot be read reads as pending, which no later verdict can then
     replace, so the batch stays in doubt;
   - an observed doubt whose own file cannot be written is kept only by its verdict record (the
     verdict file, or for a batch step the check record, which a losing second post's pending
     mark can replace); if neither can be written, it is lost. Since #722 that verdict carries `doubt_record: unavailable`, and a
     doubt the check record holds without its own file, whether its write failed or the file
     was lost later, is refused for review (`ack_doubt_record_unavailable`) and reported as
     `operator_review` `doubt_record_unavailable`, rather than read as no doubt. A review
     recorded before the file went missing reads stale. The same holds for a batch's step
     doubt;
   - a readback that finishes a pending check in the moment before the post's own doubt lands
     can report the voucher verified once; later reads, and any amendment, see the doubt;
   - a losing second post's pending mark can replace a clean verdict, and the next readback
     then checks the catalogue as it is by then, so a legitimate later change to a ledger can
     leave a lasting doubt: failing closed, but with no clear in Bridge.
4. **Amendments.** The window between the build and the manual import, and between that import
   and its first verification (follow-up 14). Only amendments posted through Bridge's own queue
   would close the first.
5. **Not #239.** A person entering the same transaction by hand is a duplicate, not a concurrent
   change. It belongs to the bank-voucher duplicate check.

The approval still asks the operator to pause other edits and imports while Bridge posts. With
these checks, that is advice that narrows the remaining windows, not the only guard.

**Evidence since the 2026-09-22 amendment.** Native posts through `post_import` of a Payment, a
Receipt, a Contra and a three-entry Receipt were observed live on licensed 7.1 Silver on
2026-09-22, on a synthetic company: each read back `posted_verified` and was then deleted by its
recorded REMOTEID (#600, live-qualification comment of 2026-09-22). That three-entry Receipt was a
native post, distinct from #466's gateway import of a Bridge-built file. The 2026-09-22
amendment's "has not yet been observed live" is superseded.

## Amendment — batch posting behind a setting (slice D2a)

`post_import` may post **2 to 50** vouchers of one saved batch in one import, only when
`BRIDGE_AGENT_ENABLE_BATCH_POST` is on together with posting. It is off by default. It is a
command-line setting, not in the MCPB extension, until a live batch post through Bridge is
proved. With it off, a batch of more than one voucher refuses exactly as before
(`import_post_requires_one_voucher`), and a one-voucher post is unchanged.

**Every safeguard applies to every voucher** (slice D1):
- each voucher's type and numbering;
- the Education boundary for every voucher's date, in the queue too;
- duplicate absence for all N, before approval and in the queue;
- one fresh REMOTEID per voucher, none recorded by any earlier intent, all recorded in the one
  dispatch intent before the POST;
- the ledger bindings, currency and bank-leg checks for every leg.

**Approval.** The native dialog (#665's nonce-bound approval) shows a summary, and for a batch of at most ten vouchers one line for each (below):
- the company;
- the count by type and the date range;
- one line per ledger with its debit and credit totals and entry count;
- the grand totals;
- "Money in by Receipt vouchers" (their debits) and "Money out by Payment vouchers" (their
  credits), which the types fix as cash/bank and the build and queue enforce;
- a Contra line (net zero) and, when the batch holds Journals, a line saying they may also move
  cash/bank ledgers;
- the standing cautions.

Order, as amended on 13 October 2026 (#746): the count and company, the company number, the
count by type, the date range, the grand totals and the money lines lead; then the company
GUID and the Tally origin, the voucher lines or the sentence in their place, the per-ledger
lines, the batch id, and the cautions. This order has not yet been shown in a running dialog
on Windows or macOS (UNVERIFIED).

A batch of at most ten vouchers lists one line for each voucher (#1278), and when those lines cannot be shown one sentence says why. Its budget is its own: 40 lines, 3,200 characters, 100
a line, and 7,000 UTF-8 bytes (under the dialog's 8,000). A summary over it is refused
(`import_review_too_large`), never cut, and the caller posts the batch in parts. A 40-line native
dialog has not yet been shown on Windows or macOS (UNVERIFIED).

**Rejected for the money line:**
- A single "bank and cash net" computed after the catalogue and group reads was rejected. It
  moves the approval text after two more reads, and adds a group read to Journal-only batches.
  The per-type lines are exact without it.
- Recording the build's leg classification in the batch record was rejected. It adds a field
  whose only reader is this line.

**Outcome.** A batch is `posted_verified` only when all of these hold:
- Tally reports CREATED N and nothing else;
- the readback verifies all N;
- the masters check finds no doubt;
- the target's voucher mark moved by exactly CREATED (`post_location.target_voucher_step`).

The step verdict is durable. It is recorded in the check record beside the masters verdict,
pending before the POST (the finished masters verdict has its own file since #911), and an
observed mismatch is kept in its own file that nothing removes. So no later readback can lose it, and neither verdict masks the other. If that file
cannot be written, the check record keeps the mismatch, marked `doubt_record: unavailable`
(#722), as it keeps a masters doubt (the residuals of #239's window 3, "After the POST").
A mismatch, or a verdict never recorded, reads `reconciliation_required` with
`batch_step_unconfirmed`. On a multi-user book a person's edit during the post trips it; that
is accepted, and loud.

**Limits.**
- A doubted batch keeps its verdict. `acknowledge_post_review` records that a person reviewed
  it, as for one voucher: from a summary of every voucher as read back, for one named doubt
  (`masters` or `batch_step`), binding that doubt's bytes and every voucher's GUID, MASTERID,
  ALTERID and fingerprint, in batch order. A review covers only the doubt it names; an edit to
  any voucher makes it stale, naming the voucher. It is refused unless all N read back. It
  changes no verdict. A `batch_step` review attests only the batch's own vouchers, not that
  nothing else in the company changed. A doubt the check record holds without its own file
  has no bytes to bind, so it is refused (`ack_doubt_record_unavailable`, #722), named or
  chosen, before any recorded review of that kind is consulted: such a review is stale, so the
  refusal names the missing file rather than the stale record (#770). A pending check that the
  review's own read finishes as a doubt whose file cannot be written is refused the same way,
  after that read. Beside another observed doubt it needs a name, unless both are held only by
  the check record, which is refused with no name needed; a check still pending or unreadable
  is not observed when the choice is made, which is before the read that can finish it. If a read
  finishes it as a second doubt (the review's first read, its read after the dialog, or another
  call's read while the dialog is open), an unnamed review is refused as ambiguous after its
  next read, before any record (#756); a named one goes on, since the person named what they review.
- The N-voucher step is PARTIAL on raw-gateway lab scripts (protocol reference §11c.5).
  Through Bridge's own post path it is UNVERIFIED until the lab proof (slice D3).
- The desktop stays single-voucher `JournalOnly`.

**Rollback.**
- **Back to slice D1's build.** D1 never records a step verdict. A batch whose step this build
  recorded as matched stays clean there. Any other batch reads `reconciliation_required`
  (`batch_step_unconfirmed`), and so does one whose verdict D1's own pending re-check drops.
- **Back to a build older than D1.** That build refuses a journal holding a batch's dispatch
  intent (`deny_unknown_fields`), so every import and verification stops, loudly, until a newer
  build is back.
- **Back to a build before batch reviews (slice D2b).** That build reads a batch's
  `masters_ack.json` (version 2) as unreadable, and ignores `batch_step_ack.json`. Both are
  display-only, so no verdict changes.
- **Back to a build before #722.** That build ignores `doubt_record` and reads a doubt the check
  record holds without its own file as no doubt again (`ack_no_observed_doubt`, and
  `operator_review` null). The verdict itself is unchanged.
- Do not edit the journal or the check records by hand to get around any of these.

## Amendment — owner decision, 2026-10-12: one posting setting for one voucher and a batch

This supersedes "exactly one voucher per call" in the sections above (the "What it can send" item
and the "Small batches" row), the MCPB key `enable_writes` and the desktop's `writes_enabled: true`
in the "Gates" item (now `enable_posting_2026_10` and `Posting::On`), row 2's "an earlier install may
still have 'on' saved", and the 2026-09-22 amendment's "one voucher per call". It replaces the
setting described in the amendment "batch posting behind a setting (slice D2a)" above; that
amendment otherwise stands, and its safeguards, summary approval and outcome rules are unchanged
(#1090).

- **One setting.** `BRIDGE_AGENT_ENABLE_WRITES` governs every post: one voucher per approval, or a
  saved batch of 2 to 50 Journals, or of 2 to 50 Payments, Receipts and Contras, under one approval
  of its summary. It is off by default. `Posting::{Off, On, RetiredSettingPresent}` replaces the two
  booleans, so "posting on, batch off" cannot be represented.
- **A new consent.** The extension maps it from a new key, `enable_posting_2026_10`, titled "Allow
  voucher posting, one voucher or a batch of up to 50". The released `enable_writes` offered one
  voucher at a time, so a value stored for it is mapped to nothing and every upgrader starts with
  posting off, as for the Terms (`agent_terms.rs`). This covers the extension only: a hand-set
  `BRIDGE_AGENT_ENABLE_WRITES=true` on the command line now admits batches with no new consent setting,
  by design (#1090), and the changelog says so. An absent or empty value, or the key's own
  unresolved placeholder, reads as off; any other value that is not a plain boolean still refuses at
  startup. What Claude Desktop passes for a new key on an upgrade is not yet measured.
- **The retired setting refuses in band.** While `BRIDGE_AGENT_ENABLE_BATCH_POST` is present, with
  any value, and posting is on, `post_import` refuses as `setting_retired` before any request; every
  other tool works. Someone who set it off on purpose is not widened silently, and a refusal at
  startup would have stopped the reads too.
- **Evidence.** The batch path is the one run live for #1516 through the extension, on a synthetic
  company on licensed TallyPrime 7.1 Silver: batches of 10, 50, and 7 and 7 vouchers each read back
  `posted_verified`, and a batch of 51 was refused as `import_post_batch_too_large` (branch
  `lab/1516-rehearsal-evidence`). That run used a lab manifest with two keys, `enable_writes` and
  `enable_batch_post`; the single key, the upgrade from 0.5.1 and `setting_retired` have not run
  live. This change moves no part of the post path.

## Amendment — 2026-10-02: native posts carry no narration tag

- **Change:** a native post (`post_import`, and the desktop Journal post)
  writes the narration without `[BRIDGE:…]` (owner decision, 2026-09-28) and
  is attributed by the post-span basis of ADR 0018 (amended 2026-10-02). The
  hand-import file keeps the tag.
- **New journal state:** the dispatch intent records the pre-POST voucher
  mark, and one post-span verdict record per batch follows the response. An
  older connector refuses such a journal; the incompatibility starts at the
  first post made with this build.
- **Rollback:** do not downgrade after posting with this build. Before the
  first such post a downgrade is harmless.
- **New refusal:** `post_mark_unrecorded`, under the admission lock before the
  intent: nothing recorded or sent, and the approval withdrawn.
- **New readback statuses:** `bound_not_in_window` and `book_rolled_back`.
  Neither is ever absence.

## Amendment — owner decision, 2026-10-06: GST invoices, Sales first

`post_import` is to post one voucher of type **Sales**, a GST invoice, in addition to Journal, Payment, Receipt and Contra. The owner decided on 6 Oct 2026 that ComplyEaze Bridge may add posted voucher types, that invoices are wanted before every other type, and that every voucher type will be needed before 1.0. Purchase is the next type and will share the invoice core; it is not admitted by this amendment.

**State at this change: built, not switched on.** The Sales type is declared and its build, approval text, post and read-back are implemented. The parts that touch no Tally (validation, classification, arithmetic, rendering, the read-back comparison, the approval text) are tested; the functions that talk to Tally (the build's admission, a re-read at post, the read-back) run under test against a scripted Tally that answers with captured bytes of one synthetic lab company, BRIDGE PILOT LAB: an invoice is admitted and recorded, a number already in use is refused, the re-read refuses under each refusal's own code, and the read-back finds the posted voucher through the server with no difference. The post itself, and the read-back's place in verification, have no test at this change and need one before the type is switched on. Sales is not in the qualified list (`LIVE_QUALIFIED_VOUCHER_TYPES`). Every Sales build is refused as `import_voucher_type_unqualified` before the first request to Tally, no file is written, the schema does not offer the type, and a post refuses a saved Sales batch on the same list. Sales joins the list in a later change, when what the rehearsal recorded in section 9.16 left owed is done (the next paragraph). Switching on is more than adding the type to the list: the tool text and the schema's invoice object return with it, the build's guidance for an invoice must never offer a manual import of the file (a hand import has none of the re-reads), and an older binary refuses the whole import journal once it holds a Sales line, so that change carries the recovery step. A verification at this change does not send the invoice read-back for a saved Sales batch that another build posted, and does not call it verified; it still reads the standard window and records its proof, as for any saved batch. Also owed before the type is switched on, because each decides the tax or the truth of a check: the customer's party type is not read (a unit in a special economic zone in the company's own state is taxed as an inter-state supply and would be admitted here as an ordinary one); the company's own registration on the invoice date is not read (a composition taxpayer charges no tax on an invoice); the duplicate-number read has no control inside its own answer, and the build is not tied to the Tally release the rehearsal measures, so on another release a filter that matches nothing would read as a number not in use: either the read gains a row it must always return, or the build admits only the measured release. E-invoicing is outside what is posted.

**The rehearsal ran on 7 Oct 2026 and is recorded in section 9.16; Sales is still not switched on.** On the rehearsal's company the duplicate-number read found a known invoice and answered an absent number with an empty collection, Tally took two of the element sets (a registered bill-wise customer, an unregistered one), every read-back field came back, and the company's `STATENAME` equalled its registration state. What the rehearsal added to the list above, each owed before the type is switched on: the check a post makes before its approval refuses a voucher whose date, type and entries equal one already in the book whatever its number, and the owner decided the same day that two invoices differing only by number must both post, so an invoice's number becomes part of that identity; a number used in an earlier financial year is admitted by the build, and Tally declined one such import (PARTIAL: that invoice also carried a next-year date and a New Ref named like an open bill, so which of the three Tally declined is not established), so the cause is to be isolated and the build is to refuse first what Tally would decline; the rehearsal's build still offered a manual import of its file in its guidance, which the paragraph above already rules out; the two element sets not posted (a registered customer that is not bill-wise, a debit round off); GSTR-1 placement under B2B and B2C, which the rehearsal's company could not show; what the buyer and consignee block changes, which a keyed invoice carried and a posted one did not at the rehearsal (written since 8 Oct 2026, never yet imported, and in no read-back); and one run of the qualifying head itself end to end, since the rehearsed build was this core plus one line. Also seen, and not owed by this type alone: a post Tally declines whole is reported as not created by the post's own readback and, by design (ADR 0018), as sent and not attributed by a later verification, so that batch stays open.

**An invoice is recognised by its number (7 Oct 2026; the owner's decision that two invoices differing only by number must both post).** The check that refuses a second post, before the approval and again under the queue's lock, recognises every other voucher by its date, type and entries; that is unchanged for Journal, Payment, Receipt and Contra, and a test pins one Payment window's whole result and the duplicate report's hashes (by tag and by span); the Journal, Receipt, Contra, bound-row and cancelled-copy paths are unchanged in behaviour and are not pinned one by one, and a batch with no invoice neither takes the journal's lock nor reads the journal for this check. For an invoice: a voucher of its voucher type with the same number, trimmed and compared without regard to ASCII case, is the same invoice whatever its figures; a voucher of that type with no number is the same invoice when its date, type and entries are, so a read that dropped the number cannot make an invoice look absent; a voucher with another number is another invoice, even with equal figures. One guard keeps the older rule where the new one could post a sale twice: while this computer's journal holds another batch with the invoice's date, type and entries that was sent to Tally and whose latest status is not a verified post, a voucher with those figures is the same invoice whatever its number, because a post whose answer was lost never binds and may be this invoice under the number it was first given. Stated limits: the guard sees only this computer's journal; an invoice that was verified, then renumbered in Tally by a person, then built again cannot be told from a second sale; the check before a post reads the invoice's own day, so a voucher with the same number on another day is covered by the build's read over the financial year and not by this check; the comparison here folds only surrounding spaces and ASCII case ("001" and "1" are different numbers here), and how Tally compares numbers is not measured, so where Tally folds more the series' own duplicate guard is what refuses; after a post the number is compared exactly; the guard lets a batch go only when its latest status is a verified post, so a batch whose answer was lost or that Tally declined keeps it on, and the refusal then tells the person to leave the invoice out and tell the user until `verify_import` confirms that batch, never to enter it in Tally by hand and never to change a figure (5 Nov 2026, the owner's ruling on #1709: a stop release does not end this guard; ending it for a batch whose received answer shows Tally created none of its vouchers waits for a lab measurement that no voucher of such a batch lands later); and a sale built twice under two numbers with both posts answered now posts twice, where before it was refused, which the build's number read and the assistant's text stand against. Not measured against Tally: any of it; section 9.16 lists the lab steps.

**Every safeguard of the direct-posting amendment applies**, and a Sales invoice adds the following.

- **One invoice per build and per post.** A batch of invoices, an invoice beside another type, and an amendment of an invoice are refused (`voucher_type_shapes_mixed`, `invoice_one_per_batch`, `invoice_amendment_not_supported`); while Sales is not qualified a caller meets `import_voucher_type_unqualified` before any of these.
- **What the masters say is read at build, never supplied by the caller.** The caller names the voucher type by its display name, and the name is checked against the book: it must resolve to the Sales class through its parent chain, with exactly one number series whose method is Manual (the series-level method, not the top-level one). The customer, sales and tax legs are classified from reserved group ancestry and the duty head, never from a ledger's name. The party's bill-wise flag comes from the V2 ledger catalogue the build already reads (section 12a.15), the same answer the On Account approval gate judges. A bill-wise party is refused (`invoice_party_bill_wise_not_supported`, #2162 item 3), so an admitted invoice's party is never bill-wise; a batch saved before that refusal, whose party is written with a New Ref and exempt from that approval, is refused when it is judged again. Every other leg is judged as before. No ledger name reaches a TDL string literal: the number and type are matched by closed-alphabet values. The number, which must follow GST rule 46(b) (at most 16 characters: letters, digits, hyphen and slash), is checked for absence among the Sales vouchers of its financial year. A book whose voucher mark is above 30,000 is refused (a PARTIAL bound: the number read and the read-back walk the book's vouchers; on one synthetic book one Sales invoice at mark 29,900 and one Purchase at mark 29,901 were built, posted through `post_import` and verified (protocol reference section 9.16), and the bound is the round figure just above those marks; no note has been posted on a book past 25,000; the read-back reads the mark again, so a book that is past the bound by then, even by the post itself, is reported as not confirmed instead of being read). The compliance listing is read for the invoice's own ledgers, so the book's ledgers set no limit (#1331). The company's state is read. A New Ref is written only for a bill-wise party. A customer is registered (a valid GSTIN in force, on a registration entry that says Regular, whose state is the place of supply) or positively unregistered (an entry in force that names no GSTIN and says so). An answer Tally did not give, a registration that starts after the invoice date, and a registration whose type is not reported (a GSTIN held only in the ledger's flat field, or an entry that names no type; these two share one code) are refused, never read as Regular or as unregistered. Refusal details follow the masking setting.
- **Re-read before approval and before the approval is spent.** The whole observation is read again before the dialog and again after it is answered, before the approval is spent, and a post is refused unless the invoice is admitted again (a refusal there comes back under its own code) and what the build recorded of the customer, the voucher type, the company's state and the sales lines it found is unchanged (`import_invoice_masters_changed`). It is also read inside the endpoint queue, under its lock, after the approval and before any dispatch intent (#1337): the post carries the reads of the invoice's admission, the queue first judges the company's currency and the book's size limit on the marks and currencies it has read, as the build does before it reads the listing, and so sends none of the invoice's reads for a book those refuse; it then sends the rest in the identity brackets of the POST, and the same judge that made the observation judges the answers and holds the result to the build's. A difference refuses the post as `import_invoice_masters_changed`, its `cause` naming the first field that differs (`voucher_type`, `party_gstin`, `party_state`, `party_registration`, `party_bill_wise`, `company_state`, and `number_control` for the journal's control, `sales_ledgers` for the sales lines the build recorded, `hsn_warnings` for the HSN/SAC warnings it recorded (the dialog counts the sales ledgers warned about and the tool responses list them), `listing_date` for a plan made on another day than the queue's (midnight fell between the last re-read, which made the plan, and the queue's judgement; midnight while the dialog is open does not), and `ledger_scope` for a named ledger regrouped, or its group renamed, since the catalogue the plan's rates request was planned from); the admission's own refusal comes back under its own code. Nothing is sent and no intent is written, the approval lapses, and the journal gains one `verification_status` line. A batch that holds an invoice without those reads, or reads without an invoice, or reads that are not the ones its invoice calls for, is refused as `import_post_admission_inconsistent`. Built and tested on the pilot lab's captured answers; it has not run against Tally, and its added time on a large book is not measured.
- **A dialog that shows what a GST document needs:** the customer with its GSTIN and registration, the place of supply, the number (which is also the reference), the bill allocation to be written, every leg, inside the same caps.
- **Read back as built.** The post's readback compares the standard fields and then reads the invoice back by type and number: `posted_verified` is kept only when the party, GST header, reference, every leg and the bill allocation match. Since 10 Oct 2026 (slice 2, the GST status only) the same read also carries Tally's GSTR-1 status flags, and only an invoice listed as included, not post-dated (since 3 Nov 2026 the request fetches `ISPOSTDATED`) and not accepted as it stands stays verified; each other state is `posted_divergent` under its own code, which stops the company's later invoices: `gst_status_uncertain`, `gst_status_excluded`, `gst_status_not_in_return`, `gst_status_post_dated`, `gst_status_overridden`, `gst_status_unreadable`, `gst_status_not_reported` (protocol reference section 9.16). Each sales line must also read back with an HSN/SAC code and the kind of master Tally took it from, or the invoice is `posted_divergent` under `invoice_line_hsn_unresolved` (the code's value is not judged; the response shows every sales line's code and source).

**What it cannot send:** IGST, cess, items, credit and debit notes, a reference of the caller's own (the reference written is the invoice number), new ledgers, batches of invoices, amendments, and anything a book's types, ledgers and company state do not establish.

**Qualification (PARTIAL).** Sales is not in the qualified list. Its shape rests on section 9.16, which marks the 7 October rehearsal PARTIAL: its answers are not in this repository (six were removed in `4a3f2bb6`; the counters, verdicts, open-bill read and GSTR-1 screen were never committed). The 9 October captures of BRIDGE PILOT LAB, committed as the `pilot-lab` fixtures, show some of the same behaviour, and that section marks each such sentence VERIFIED on its own. In the rehearsal two invoices built by ComplyEaze Bridge were posted and read back as built. Sales is qualified when what that rehearsal left owed is done, and the pull request records what is not measured.

## Amendment — owner decision, 2026-10-08: the order of the GST Sales slices after the invoice core

The owner approved this order on 8 Oct 2026: lab groundwork first, then each guard as a refusal inside the Sales build. Nothing below is built yet. It fixes the order of the work that follows the Sales invoice core (#1342, a draft at this change, with its own amendment "GST invoices, Sales first" and the owed list there and in its protocol-reference section), so that each slice's pull request can cite one place. A slice that is later dropped or reordered says so here with a dated note. Every safeguard of the earlier amendments applies to every slice, and no slice below switches Sales on. Where a slice names a decision still to be taken, that decision is made, and recorded, before the slice is built.

**Where the guards go.** Each check below is to be a refusal inside the Sales build, so a build that would fail it is refused on every call. It is not a separate read tool, because a check a caller must remember to run does not guard a build that skips it (AGENTS.md P2, P7).

**Before any slice: lab groundwork, no code.** None of the slices can be proven until these hold.

- A lab company made of synthetic data, whose own GSTIN Tally accepts as valid. On the 7 Oct rehearsal's company Tally's GSTR-1 counted all four vouchers as uncertain and gave the company's registration details as invalid or not specified; the cause was not isolated, and a status check proves nothing on a company whose registration details Tally reads that way. Its GSTIN stays within the synthetic family that test fixtures may carry.
- An unregistered buyer keyed by hand on screen, then read natively. This gives the fields Tally itself writes for such a buyer.
- A Gold edition the lab can reach, so that the Sales slices are also measured on the edition a client's book may use. The 7 Oct Sales rehearsal ran on Silver; Sales on Gold rests on hand imports only. This is a measurement prerequisite, not a release gate: the concurrent-writers amendment keeps one policy for every edition.

**Slice 1 — refuse an incomplete company registration.** The build is to read the company's own GST registration in force on the invoice date: GSTIN, registration type, state and applicable-from. It is to refuse a company whose registration is absent, starts after the invoice date, is not Regular, or any of whose fields Tally does not return. A missing field is refused, never read as Regular. More than one registration in force on the date is refused until how one is chosen is decided. This closes the owed item "the company's own registration on the invoice date is not read". Today the core reads only the company's state.

**Slice 2 — GST status and the buyer block in the Sales read-back.** The read-back is to read each posted invoice's GST status (Tally's included and uncertain flags) and the buyer and consignee fields the build wrote. `posted_verified` is to be kept only when the invoice reads as included and not uncertain, and those fields equal what the build wrote. A status that reads uncertain, or that the read does not return ("not established"), keeps the invoice out of `posted_verified` and counts as GST-uncertain for slice 4. Equality with what the build wrote does not show the names are right: the build writes the ledger name, because the mailing name is not read, and that read stays owed in the core's list. The slice's lab evidence compares a posted invoice, field by field, with a hand-keyed invoice of the same shape on the same company. Not measured: whether the status fields come back in a field-listed read, or only in a native one.

**Slice 3 — refuse a sales ledger whose GST details do not fit its leg.** The build is to read each sales ledger's GST rate, HSN/SAC and taxability as of the invoice date. It is to refuse a ledger that is not taxable, a ledger without an HSN/SAC, and a leg whose ledger rate differs from the slab the invoice's tax amounts imply. This closes the blended-bill item owed in the core's list. It is also to read the rate of each tax leg's duty ledger, where the book gives one, and refuse a tax leg whose ledger rate is not that slab's share for its head (how Tally states a duty ledger's rate is not yet measured): the core reads no duty ledger's rate either, so a bill at one rate posted to another rate's duty ledgers passes whenever its amounts fit a slab, and a bill with lines at two rates can pass on one pair of heads as a single blended rate. One decision comes first: what a sales ledger, or a duty ledger, with no rate of its own means.

**Slice 4 — a stop latch per company, with a release.** A Sales batch for a company, keyed by the company's GUID, that ends `reconciliation_required`, `posted_divergent` or GST-uncertain (as slice 2 defines it) is to block every further Sales post for that company. The latch lives in the import journal, so it survives a restart. Its release is a person's recorded act, naming the batch, in a native dialog the model cannot answer. Today's acknowledgement step (`acknowledge_post_review`) is not that release: it admits only a review of a doubt beside vouchers that all read back verified, and it unblocks nothing. Slice 4 is to extend it, or add a release beside it, for every state that latches. The release owed in the core's list is to ship in this slice: the core's number control refuses a build, on a book whose voucher mark is not 0, for a company that has sent an invoice but holds none verified posted (`invoice_number_control_unavailable`), which, before this slice, never cleared when Tally declined that invoice or it was deleted, so a latch shipped without the release would add a second lock with no key. Decided in the slice's pull request: whether a declined or lost-answer batch also sets the latch, and whether a later verification that reaches `posted_verified` lifts the latch by itself.

**After slice 4 (listed for order only).** These come after slice 4: switching Sales on once the owed items of the core's list are done; several invoices per approval, after batch posting's own proof (#1090); invoices from a CSV file in a template ComplyEaze Bridge defines, through the proposals route, generalised beyond bank statements; and two rates on one invoice, after measurement.

**Rejected while the order was drafted:**

| Rejected | Why |
| --- | --- |
| A standalone readiness read tool | A check a caller can skip does not guard the build. |
| Creating masters through the approval window | It would ship a second dispatch path into the release (AGENTS.md P8). |
| An xlsx reader | It needs a new dependency, and the bank-statement crate already reads CSV. |
| A reader for one billing layout | One layout is not a product shape. |
| Rollback inside ComplyEaze Bridge | No compensating Tally operation is implemented and verified (Decision, above). |

**Not measured.** None of this has been measured against Tally: the native shape of a company's GST registration, the native shape of a sales ledger's dated GST rows, the transport of the GST status fields, and where GSTR-1 places a posted invoice.

## Amendment — 2026-10-09: the Sales stop, and its release (slice 4)

Sales stays off; this builds the guard that has to exist before it is switched on.

- **What stops a company.** A Sales batch of a company that was sent to Tally (it has a dispatch intent) and whose latest journal status is not `posted_verified` stops every further Sales build and post for that company, until it verifies or a person releases it. The journal holds only `built`, `dispatch_started`, `response_received`, `posted_verified` and `verification_incomplete` as batch statuses, so the states the slice order names all land here: a post whose answer was lost, a post Tally declined, a readback that does not match (`reconciliation_required`, `posted_divergent`) and, after slice 2, a GST status that reads uncertain or not established. A batch only built, or one whose approval a person declined, was never sent and stops nothing. The fold fails closed: a batch counts when any voucher in it is an invoice, whether or not its number or date can be read.
- **Decided: a declined or lost-answer batch latches; a verified one lifts it.** A batch Tally declined, or whose answer was lost, was sent and never verified, so it latches: whether the invoice is in the book is the person's to check. A later `posted_verified` of the batch lifts the stop by itself, and voids a release made before it, so a divergence found after that stops the company again. A re-read that stays unverified does not re-stop a released batch.
- **Where it is checked.** In the Sales admission, first and from the journal alone, so a stopped company's admission sends Tally no request of its own (`invoice_company_stopped`, naming the batch); in the build under the exclusive admission lock before a file is written; and in the post under the same lock, before the approval is spent and before the dispatch intent is written, because an approval dialog can stay open while another batch goes out. It judges only a batch that holds an invoice: a stopped company stops no Journal, Payment, Receipt or Contra. Verifying, reconciling and releasing a stopped batch are never stopped by it.
- **The release.** `acknowledge_post_review` with `doubt` set to `invoice_stop`, naming the batch. It is not one of that tool's review doubts and records no review: it appends a `stop_release` record to the import journal, bound to the batch's sha256, only after the native dialog the model cannot answer, and only for a batch that was sent, holds an invoice and stops the company now. It needs no voucher row, because a declined or deleted invoice reads back none, and it stands on no read: nothing later depends on what the release's read saw. It tries a fresh readback so the dialog can say what ComplyEaze Bridge sees, decided on the invoice's own row (matched by its `bridge_txn_id`) by its status and reason: found (verified but duplicated or needing reconciliation, divergent, cancelled or optional), not established (every other status, including `sent_not_attributed`, which every later read of a native post never bound to its voucher gives for a voucher its content cannot find, and `bound_not_in_window`, which a bound one gives when its voucher is gone, so the release never says "not found"), or unreadable. A status or reason the release does not place reads as not established, never found. A read that fails, for any cause, is shown by its code and the release goes ahead: many causes repeat on every retry (a book too large to count, a product or licence an absent verdict is not qualified for, a company or endpoint that no longer matches the batch), and a list of the ones waiting cures would have to be kept complete by hand, while leaving one out leaves the company stopped for good. The trade: a person can release while Tally is not running at all; the dialog then says ComplyEaze Bridge reports nothing about the invoice. Only a cancelled call (`request_cancelled`) is refused, before any dialog, because no one is there to answer it. What was seen is journaled beside the release (`release_seen`: `found`, `not_established` or `unreadable`), as evidence of what the person was shown, and returned as `seen_at_release` with `seen_detail` (the row's status, the failure code, or `invoice_rows_repeated` when the read gave the invoice more than one row). The dialog is the existing review dialog: its title and button name a review, so the text it shows opens with what is being released and what that allows, and shows any name from the book with a character that could reorder or hide text as `?`. A dedicated title would need the approval seam gate extended, and is left for a later slice.
- **The number control.** The release is what clears `invoice_number_control_unavailable`, which could never clear when Tally declined an invoice or it was deleted. A released batch, whatever its release's read saw, is never the control the next build reads against and no longer counts as sent: no read at a release can show that the number read works on this Tally, and a control the read cannot find would refuse every later build (`invoice_number_control_missing`). An earlier verified invoice of the company stays the control; with none, the company is back on the path of a company with no invoice standing as sent, where the new invoice's own readback is the check. That is a weaker guard for each invoice until one verifies, and the stop re-latches the company if that invoice is not verified either.
- **A control Tally no longer holds.** `invoice_number_control_missing` names the control's batch. When that invoice was deleted or re-dated in Tally, or the books were restored, `verify_import` on the batch is expected to stop reading it `posted_verified` (from the code: any voucher short of verified makes the batch `verification_incomplete`; not measured for a Sales invoice on a Tally). From then on it is not the control, and, having been sent, it stops the company like any sent invoice that is not verified, until a person releases it. A control Tally still shows is the case below, with no release path.
- **Not changed, and owed.** The already-posted check ignores a release: it refuses a rebuild of a repeated `bridge_txn_id` (the id, the date and the amounts equal), and, once the stop is released, it is the only local refusal of a rebuilt invoice besides the number control, because the model chooses the id; it matches neither the invoice number nor the ledgers. What refuses the same sale issued again under a new id is Tally's book, read at the build (the number over the financial year) and before the approval, where an unverified sent batch makes the match by figures under any number as well; the next amendment records this. A batch imported by hand has no dispatch intent and does not stop anything; the next amendment decides it. `invoice_number_control_missing` while Tally still shows the controlling invoice (the number read itself does not work on that book) has no release path yet. That is a blocker for switching Sales on: it needs a person's confirmed way to drop a control, in the same kind of dialog. Where the controlling invoice of a native post was deleted, `verify_import` of its batch reads it unverified (a native post's voucher is never read absent, so no product qualification is asked), which stops the company, and a person's release then drops it as the control. A hand-imported Sales batch (its file imported in Tally, with no dispatch intent) can be the control as well, but never stops the company and cannot be released: once its invoice is deleted, `verify_import` reads it `not_found`, and so no longer verified, only on a Tally whose product, release and licence qualify an absent verdict; on any other it refuses before it writes a status, the batch stays the control, and `invoice_number_control_missing` stands for it too. An invoice's GST status is not read until slice 2.
- **Not measured, and a blocker for switching Sales on.** Every build after a release that leaves no verified invoice of the company stands on that path, and so on the Sales type's own prevent-duplicates flag, which is not measured on a Sales type (protocol reference §9.8 measured Journal and Payment only, PARTIAL). On a Tally whose number read matches nothing, a released invoice kept as the control would have said so (`invoice_number_control_missing`); with none kept, that is not detected, and each invoice instead goes round once: posted, its read-back fails, the company stops, a person releases it. Acceptable while Sales is off. Measuring that flag on a Sales type, and a way to detect a number read that matches nothing without a standing control, are owed before Sales is switched on. Nothing yet records that a build stood on this path after a release.
- **Rollback.** A binary older than this change refuses an import journal that holds a `stop_release` record or its field, loudly, as for every earlier journal field. A release can exist only beside a sent Sales invoice, which no released build can produce while Sales is off, so no installed journal is affected. Do not downgrade after a release has been recorded.
- **A downgrade once Sales is on (added 3 November 2026, #2162 item 4).** Decided: a Sales invoice stays in the one import journal, and a downgrade is ruled out the way the `stop_release` record above rules it out. Every voucher of a batch line denies fields it does not know (`ImportVoucher`, `src-tauri/src/agent_import.rs:202`), and one line a release cannot read refuses the whole journal (`scan_records`, `src-tauri/src/agent_import_ledger.rs:1416`). So once a Sales batch is saved, every import and verification stops on a release that cannot read it, Journal, Payment, Receipt and Contra included. Releases up to `mcp-v0.5.1` do not know the Sales type. `mcp-v0.6.0` does not know `sales_ledgers`, which every Sales line writes (`InvoiceObserved`, `src-tauri/src/agent_import_invoice.rs:83-84`). `mcp-v0.6.1` reads the line itself, but not every record a Sales batch can gain: a content review (#1039) and a person's settlement (#1709) are status kinds first read by `mcp-v0.7.0`, an older binary refuses the whole journal holding one (`StatusKind`, `src-tauri/src/agent_import_ledger.rs:119-137`), and an invoice batch can gain either: neither checks the voucher type, each says it lifts no invoice stop (`src-tauri/src/agent_import_content_review.rs:10`, `src-tauri/src/agent_import_settle.rs:13`), and `settle_preview` names the batch's invoice stop (`src-tauri/src/agent_import_settle.rs:159`). So `mcp-v0.7.0` is the oldest release that reads every record a Sales flow writes, and the one the release notes name.
  - **The recovery** is to install the release that switched Sales on again, or a later one. The journal is never edited by hand.
  - **The release notes.** The change that switches Sales on adds this entry, or one that says the same: "Once a Sales invoice is saved, do not install a release older than `mcp-v0.7.0` on this computer: it can refuse this computer's import journal, and then every import and verification stops there, Journal, Payment, Receipt and Contra included. To recover, install this release or a later one again. Do not edit the journal by hand."
  - **What holds it.** `the_sales_line_this_build_writes_is_read_by_mcp_v0_7_0` (`src-tauri/src/agent_import_post_e2e_tests.rs`) builds the pilot lab's invoice from its captured answers. It checks that the line holds no field path and no enum value beyond those `mcp-v0.7.0` wrote for the same replay, run on that tag. The replay's party is unregistered, with no HSN warning, cash-in-hand answer or approval, so the test also fills those members on the same line, reads and writes it again through this build's types, and checks the paths against the tag's types, read from its source rather than a run. A field added to the line fails the test, and so does an enum value a line in the test writes. The change that adds one then either leaves it out when it is empty or raises the release named here and in the notes. The test covers the batch line only. A status record kind the switching-on change adds is refused by older releases the same way, and that change names it, as this amendment named `stop_release`.
  - **Considered and not built: a Sales journal of its own**, as #2162 item 4 proposed and as #1545 did for master writes. A release older than such a file never opens it, so a downgrade would leave Journal, Payment, Receipt and Contra readable, with Sales batches simply not seen. It was not chosen because a Sales invoice moves the same voucher mark as every other voucher. The rollback cover orders its records by their count within one journal (`records_before_read`, `src-tauri/src/agent_import_ledger.rs:250`). Splitting the journal into two files breaks that order, in the write path's most safety-critical proof. #1545's master writes share no such state. It stays the alternative if a downgrade below the switching-on release must keep vouchers posting.
- **Tests.** The journal folds and their validation; the admission refusal with no request sent; the release, after a post shaped as production writes it, declined, approved, going ahead after a read Tally did not answer and after one that fails the same on every retry, refused for a cancelled call, with the stop lifting during its read, with the stop changing under the dialog, with the stop lifting and returning while the dialog is open (not released), and with nothing to release; what was seen placed for every status the verification writes; a released invoice never the number control, and an earlier verified one staying the control across it; a control that no longer verifies stopping its company until released, with an earlier verified invoice becoming the control; the missing-control refusal naming the control's batch through the admission; a stopped company not stopping a Payment; and a pin that the post asks the stop under its lock, between the duplicate check and the spending of the approval. A Sales post cannot run end to end until Sales is qualified, so the post's check is pinned by position, not exercised.

## Amendment — 2026-10-09: an invoice is posted natively or not at all, and what refuses a rebuild

Sales stays off. This settles two things the stop amendment left open.

- **No hand import of an invoice.** A file imported in Tally by hand skips the stop on an unverified invoice, the duplicate checks, the reads on either side of the approval and the readback, and it has no dispatch intent, so the stop and the twin check ignore it, and the already-posted check and the number control see it only once a verification reads it `posted_verified`. The build therefore writes no invoice file unless `post_import` would accept the saved batch: with voucher posting switched off, or for a saved invoice `post_import` would refuse, the build is refused before any read of Tally in the first case (`invoice_post_not_enabled`) and before the file in the second, with the code `post_import` would give, except for its three approval-text refusals (a line break or a character the dialog cannot show, or a text too large for one dialog), which also refuse the other voucher types and so carry invoice codes of their own here. The second judges the saved invoice by the post's static admission only; the re-reads at post time can still refuse it. The file is still written for an invoice `post_import` accepts, because `post_import` compares the saved file with what it renders. The build's guidance for a saved invoice names the posting route as the only route and tells the model not to import the file by hand; the shared warnings stay. A person who imports the saved file by hand anyway, and a later build of the same figures under another number, is not seen; that is a stated limit. Switching Sales on makes invoices depend on the voucher posting setting, whose label then has to name invoices.
- **A declined invoice is issued again under the same number.** After a release whose read did not report the invoice found (`seen_at_release`), the model builds it again under a new `bridge_txn_id` and the SAME invoice number; after one that reported it found, it does not. The check before the approval refuses the invoice if Tally holds a voucher of its type with that number on its date or, while the earlier batch stays unverified, one with the same figures under any number on that day; the build's number read refuses it too where that read works on the book; after a release that leaves no verified invoice nothing shows that it does, and the post then stands on the Sales type's unmeasured prevent-duplicates flag (the stop amendment, "Not measured"); the post's own readback and the stop re-latch if it is not verified. The remediation no longer tells the person to enter the invoice in Tally as well: a hand entry followed by a retry is how a sale is booked twice. A released batch keeps counting for the twin check on purpose; counting it no longer would let a rebuilt invoice under a new number past a hand entry. Counting every unposted built draft as a twin was rejected: a forgotten draft would refuse a second identical invoice the same day, which narrows the rule that two invoices differing only by number both post.
- **Stated limits.** An invoice re-dated in Tally and then released is not seen when it is rebuilt under a new number on its old date. Not measured: whether Tally can finish creating an invoice after a lost answer, once the release's read has run; whether any part of a declined invoice import remains; whether the `[BRIDGE:id]` narration tag of a hand-imported file prints on the invoice.
- **Rollback.** No journal record or field changes. A revert restores the earlier guidance and removes the refusal.


## Amendment — 2026-10-09: the company's own registration on the invoice date (slice 1)

Sales stays off. This closes the owed item "the company's own registration on the invoice date is not read".

- **What is read.** The Sales admission's fourth read is now the company's tax units (a `TaxUnit` collection with every field; protocol reference §12a.19), in place of the company's state. The company's own row holds no GSTIN, so the state read could not have carried it.
- **What is refused.** The build refuses unless exactly one GST unit is in force on the invoice date: the unit's latest dated registration row on or before that date says `Regular`, is not inactive (`ISINACTIVE` No), and names a state that the unit's GSTIN carries; the GSTIN must be valid and held alike as the unit's `GSTREGNUMBER` and its `TAXREGISTRATION` attribute. Each refusal has its own code: none in force because the book holds no GST unit (`invoice_company_registration_absent`), because each starts later (`_not_yet_in_force`) or because the row in force is inactive (`_inactive`); two or more in force (`_ambiguous`, until how one is chosen is decided); a type other than Regular, such as composition (`_not_regular`); a dated row missing its date, state, type or inactive flag, or carrying a date or state that does not read (`_incomplete`); a unit whose markers disagree, two different rows on one date, a GSTIN that is invalid, unequal to the attribute or of another state, or a unit that records an earlier GSTIN (`_inconsistent`: the GSTIN is held once per unit and is not dated, so an invoice dated before a change would carry the new one). A unit whose GUID is not the company's refuses the whole answer (`_unbound`), rather than leaving it out of the count. An answer with no unit at all, not even the default one, is a failed read (`invoice_company_registration_unread`), as are a unit without a GUID (`invoice_tax_unit_without_guid`) and a malformed answer. Nothing falls back to the unit-level type, state or dates, which are empty on a registered unit.
- **The supplier's state is the registration's.** The state of the row in force replaces the company's `STATENAME` wherever the build used it: the place-of-supply rule and the `company_state` it records. A saved batch keeps its field; one built before this change whose two states differ is refused at post as `import_invoice_masters_changed`, which fails closed. The re-reads before and after the approval run the whole admission again, so a registration that changes under the dialog is refused under its own code. No journal record or field changes.
- **Not changed.** The invoice still carries no `GSTREGISTRATION` or `CMPGSTIN`, which a hand-keyed invoice carries: whether Tally fills them on an import that omits them is to be read on the lab's next post, and writing them belongs to slice 2.
- **Evidence and limits.** One synthetic company's answers. The shape was first read before any voucher was keyed, from the same collection typed by hand in UTF-8; the answer to the code's own request (UTF-16, as the code sends it) was then captured on 9 Oct 2026 (`pilot-lab-tax-units.utf16le.xml`), after ten vouchers had been keyed (section 12a.19), and is what the admission tests replay. Not measured: a company with GST off (when this was written the company's GST flag was not read, so such a company that still held a Regular unit in force was admitted; it is read and refused since #2466, item 16 below); several registrations; how Tally writes an inactive or composition registration and a changed GSTIN (the refusals assume the fields named above carry them, as their names say; the tests edit the captured bytes to those values); two loaded companies (a unit of another company is refused, which fails closed); a voucher type bound to one tax unit, which is not read.
- **Rollback.** A revert restores the state read. No journal record or field changes.

## Amendment — owner decision, 2026-10-10: master writes through the one approved path (dated deviation)

The owner approved this direction on 10 Oct 2026: "yes to the direction for today, improve later". It reverses one row of the 8 Oct amendment's rejected table, "Creating masters through the approval window". The reason given there, a second dispatch path into the release, stays true of any second path. This amendment adds none. Nothing below is built yet. Every slice ships as a draft behind a setting that is off by default, and is measured on a lab company before it is switched on.

**What changes.** Production may send three new write classes, each only through `post_approved_import`, the single dispatch path, with its queue, admission reads, all-company marks aim, wire lock, durable intent and native approval:

- creating ledgers;
- altering a ledger's GST, registration and state blocks, and renaming a ledger;
- creating and altering voucher types.

The request becomes a two-variant type, vouchers as today or a master batch. Each variant brings its own admission reads, approval binding, intent payload and verification. The two variants share no defaulted behaviour.

**What still cannot be sent.**

- Deletes of any master.
- Openings.
- Stock-in-Hand ledgers.
- TDS and TCS ledgers where those features are on.
- Caller-supplied XML. Requests are rendered by Bridge.
- Any class not named above.

**Rules that carry over unchanged.**

- Every write is approved in the native dialog. A master dialog lists one master per item and refuses rather than cuts at the existing caps, so a large class is approved in parts.
- The company is pinned by its full identity tuple. The company name in the import request is never treated as a guard.
- Success is decided by reading back, never by Tally's counters. Counters and the company's master mark (`ALTMSTID`) are doubt signals only. Two master creates moved the mark by two (TALLY_PROTOCOL_REFERENCE §10, VERIFIED), and a gateway ledger rename by one (§11c.5, VERIFIED, synthetic company). On screen, a ledger create, regroup, opening change and delete each moved it by one (§11c.5, VERIFIED, one run each), and renaming the base currency and restoring it moved it by two, then one (§11c.5, PARTIAL). The earlier lines above that call a regroup's step not yet measured predate those screen runs. The step for a list alter and a voucher-type write is not measured, so a step other than the expected one is recorded as doubt, and only reading back decides. For a ledger create on a later call, the step is judged otherwise (amended 30 Oct 2026, below).
- An outcome unknown after bytes were sent is never re-sent. It is reconciled by reading back.

**The dated deviation.** On 3 Oct 2026 the owner chose a different write shape, recorded here for the first time: a ledger was to be created in two requests, a Create carrying only the name and parent, then an Alter setting its other fields, subject to a lab run. That run has not been made. One reason for leaving it is measured: a ledger's GST duty head is settable at Create and silently not settable at Alter (TALLY_PROTOCOL_REFERENCE §8.3, measured both ways). Two are design judgements: it takes two writes where one approval covers one request, and it can leave a ledger half made. This amendment instead creates a ledger with one direct Create, under four conditions:

1. **Before.** An absence check runs inside the queue, over every ledger and group name and alias.
2. **Before.** The company's master mark must be unchanged from the binding read to the last read before the request.
3. **After.** Each created name must resolve to a master that did not exist before, and the counters must show only creates. A name that resolves to an existing master, or a counted `ALTERED`, is reported for reconciliation, never as created. So is a mark step other than one create's, judged at both moments by different measures (amended 30 Oct 2026, below). Straight after the POST, the target company's mark must have stepped by exactly one (by the batch's size for several ledgers in one request, amended 31 Oct 2026, below). On a later call, whose read may follow other work in the book, the created ledger's `ALTERID` must be the mark at the intent plus one, the value each measured gateway ledger write gave the ledger it wrote (TALLY_PROTOCOL_REFERENCE §9.4j). A later call therefore settles a step of two whose other change came after the create. It keeps open a create that another change came before, and a ledger changed since its create. No import option such as `IMPORTDUPS` is sent: with `@@DupIgnoreCombine` an identical re-sent Create was still counted `ALTERED` (TALLY_PROTOCOL_REFERENCE §9.4g, PARTIAL, one run per envelope).
4. **Owner's acceptance.** Between the last read and the request, no read can close the window. A ledger created there by someone else under the same name is not refused: it is overwritten in place. A Create on an existing name replaced that ledger's parent and bill-wise flag, changed together in one run, and was counted `CREATED 0, ALTERED 1`; an opening balance was replaced when one was supplied, and kept when omitted in a Create that changed nothing else (TALLY_PROTOCOL_REFERENCE §9.4g, PARTIAL, one Silver company, one run each; IMPLEMENTATION_GUIDE §3.6). An omitted opening alongside a parent or bill-wise change, which is what Bridge's Create would send, is not measured, nor are other fields. The overwrite keeps the other ledger's GUID, which the earlier read never saw, so the name check cannot tell it from a create. Only the `ALTERED` counter and a mark step larger than one create's (the other person's create also moves it) can show it, and both are signals, not proof (on a later call, amended 30 Oct 2026, below). Its earlier values were never read, so nothing can restore them. The owner accepts that consequence, not an unnamed window.

**List fields.** An Alter that carried a stock item's GST list replaced the whole list, on one book, once (TALLY_PROTOCOL_REFERENCE §9.4a); a ledger's lists are not measured and are treated the same. So a list is sent as exported, with any new dated entry added, under a check that the ledger is unchanged since it was read. The result is verified by comparing the whole ledger before and after.

**Not measured.** All of these remain unmeasured:

- How Tally resolves a new name against an existing alias, a case or space variant, or a group of the same name.
- Whether a ledger's registration history is appended or replaced by an Alter.
- Any write of a sales ledger's GST rate and HSN lists.
- Every voucher-type write.
- The class-batch dialog seen live.
- The master mark's step for a list alter or a voucher type.
- What else a Create on an existing name replaces (a GSTIN, a ledger's GST lists) beyond the three fields §9.4g measured.

Each slice names the lab measurement it waits on.

## Amendment — 2026-10-25: what Sales still owes before it is qualified (#1764)

Sales stays off: `LIVE_QUALIFIED_VOUCHER_TYPES` does not list it. Every Sales build and post, and the verification of a Sales batch that was never sent, is refused before the first request; a Sales batch that was sent (only a local build could have sent one) is read by the standard window and never verified as an invoice. This puts the bill-of-the-same-name risk that the voucher-writes reference records for the GST Sales invoice (section 9.16, "Not established") on the list the change that adds Sales must settle, with what closes it; records the state of the tax ledger's own rate against the code at this date; and corrects the evidence label of the rehearsal.

- **A bill of the same name. Owed.** For a bill-wise customer the party leg is written as a New Ref named by the invoice number, and the customer's existing bills are not read. Whether Tally merges that New Ref with an open bill of the same name on the same ledger (an opening balance, a Journal, last year's invoice) is not measured. The read-back requires exactly one New Ref named by the number with the party amount, so a merge that changed the voucher's own allocation would show, and one that left it unchanged might not be seen. It is closed by either of two things: a read of the customer's open bills in the Sales admission (so it is re-run under the lock and the queue, #1337, not only before the build), with a refusal of an invoice number that already names an open bill of that ledger; or a lab measurement that Tally does not merge them, with the read-back extended to compare the bill. Sales is not added to the list until one of the two is done. **Measured, 3 November 2026 (#2162 item 3, PARTIAL):** Tally merges. Where the customer held a bill of that name, from a Journal, a bill a Receipt had settled, or an opening balance, Tally stored the invoice's New Ref as an Agst Ref against that bill, and the settled bill reopened (protocol reference §9.16, the bullet "A bill of the same name"). So the lab measurement cannot close this, and a read of the customer's open bills alone does not either, since a settled bill is not open. The read-back reads each case as `bill_allocation`, after the post.
- **The tax ledger's own rate. Closed in the build for the shape measured.** #1764 as filed on 16 October said a tax ledger configured for another rate was not noticed. Since the per-line tax work of 18 October (#1513) the build reads each tax ledger's own rate of tax and rounding. It refuses the invoice when that rate is not half the sales ledgers' rate (the rate per head), or is absent, zero or unreadable (`invoice_tax_ledger_rate_mismatch`); when the ledger's rounding method is anything but Not Applicable or its limit is not zero (`invoice_tax_ledger_rounding_unsupported`); when one of its own GST rows carries a rate, which no captured tax ledger does, or holds an element the lab's rows did not (`invoice_tax_ledger_gst_rate_unmeasured`); or when the listing did not return the ledger (`invoice_tax_ledger_rate_unknown`). What stays not measured is how a rate row that changes during the year is read, which section 9.16 ("Not established", the tax check's reach) lists for the sales ledgers' GST rows.
- **The rehearsal's evidence label.** The 7 October rehearsal is recorded in section 9.16 as PARTIAL unless marked. Most of its answers are held privately and are not in this repository; six were once committed as `sales-rehearsal` fixtures and removed in `4a3f2bb6`; and the GSTR-1 screen was read and transcribed, not captured. This reference marks an observation whose answers are held privately PARTIAL, as it does for the 6 October reads, because a reader of the tree cannot check them. The change that qualifies Sales commits the answers it rests on as captured fixtures where that is possible.
- **Carried into that change:** it links #1764; and once Sales is on, an invoice record in the import journal makes an older release refuse the whole journal, which the release notes say.

## Amendment — owner decision, 2026-10-30: the master mark step on a later call (dated deviation)

The owner accepted on 30 Oct 2026 the behaviour #2166 built for condition 3 of the 10 Oct amendment (master writes through the one approved path). Condition 3 above is reworded to match it. This amendment changes no code.

**What deviates.** As written on 10 Oct, condition 3 sent every mark step other than the expected one to reconciliation, at any moment. Since #2166 (Fixes #2165) that holds straight after the POST: a step of two or more is `reconciliation_required` with `target_mark_step_not_one` when no earlier state applies (a counted `ALTERED` or a name that resolves to an existing master gives `posted_into_existing_master` first, and a moved mark in another loaded company gives `master_write_located_elsewhere` first), and a mark that did not move forward keeps its own reason, `target_mark_not_moved`. On a later call, which reconciles an earlier send, the step is not read from the company's mark, which ordinary work in the book may have moved past. It is read from the created ledger's own `ALTERID`:

- **The intent's mark plus one.** The check (`target_mark_step_one`) passes. With Tally's counters on file, a step of two whose other change came after the create, and before the read-back, can therefore settle `posted_verified`, where the 10 Oct text would have kept it open. With the answer lost, the same `ALTERID` gives `posted_unattributed`, as before.
- **Above that.** The batch stays open with `ledger_altered_since_create`: another master change came before the create, or the ledger was changed after it. A ledger edited after its create is in this case only where its batch is still open on a later call and the edit moves the ledger's `ALTERID`. A clean create judged straight after the POST settles `posted_verified`, and a later call on a settled batch answers from the journal without reading the book (`reconcile_master_batch`), so it never sees a later edit; a batch stays open to a later call when its first verdict could not be read back or recorded. An edit sent through the gateway moves the ledger's `ALTERID` (TALLY_PROTOCOL_REFERENCE §9.4j); what an edit keyed on Tally's screen does to it is not measured. Before #2166 a later call on an open batch read such an edit `posted_verified` if it left the compared fields as sent.
- **At or below the mark.** The batch stays open with `ledger_alter_id_not_after_intent`.

The step is not judged on a later call that finds no ledger, or that has no intent mark for the target company. It then stays unchecked, and an unchecked step blocks both `posted_verified` and `posted_unattributed`, so such a call can only end `confirmed_absent`, `posted_into_existing_master`, `master_write_located_elsewhere` or `reconciliation_required`.

**Why.** A later read follows whatever the book did after the POST, so the mark's step by then says nothing about the window between the last read and the POST. The ledger's `ALTERID` does: each measured gateway ledger write moved the mark by one, to the written ledger's `ALTERID` (TALLY_PROTOCOL_REFERENCE §9.4j). The lost-answer state `posted_unattributed` already places a create by the same rule (`FirstChangeAfterIntent` in `agent_master_verdict.rs`).

**Condition 4 on a later call.** Condition 4 names the `ALTERED` counter and a mark step larger than one create's as the signals of a same-name ledger overwritten in the window. On a later call the second signal is the ledger's `ALTERID` instead. The other person's create moves the mark past the intent's, and Bridge's own Create on that name is a gateway ledger write, which moves the mark by one to the written ledger's `ALTERID` (TALLY_PROTOCOL_REFERENCE §9.4j); so the overwritten ledger reads at least the intent's mark plus two, as `ledger_altered_since_create`. With Tally's counters on file the same case returns `posted_into_existing_master` from the `ALTERED` counter first, so the `ALTERID` signal decides only when the answer is lost.

**What it rests on, and its limits.**

- §9.4j is VERIFIED for one synthetic book on licensed TallyPrime 7.1 Silver only, for ledger `Create` requests; groups and other master types are not measured. On 7.2 one create's mark step of one was seen once, in the approval-box row of 28 Oct recorded on #690 (PARTIAL, not in the reference); the ledger's `ALTERID` was not read there. If 7.2 steps the mark otherwise, straight after the POST a create goes to reconciliation, which fails closed. If 7.2 places a written ledger's `ALTERID` otherwise, most placements keep a clean create open on a later call, which would be seen at once, but one would fail open: a written ledger given the mark from before the write would read the intent's mark plus one after exactly one other master change, and a later call would settle it. That placement is not measured; until 7.2's placement is, the later-call check rests on 7.1's rule.
- One ledger per request. A request of several ledgers would step the mark by their count, which neither check knows yet; a stored batch of more than one item is refused before anything is sent. (Replaced on 31 Oct 2026: several ledgers in one request, below.)
- An alteration that leaves the ledger's `ALTERID` where it was is not measured. A change of that kind after the create would not show here; the read-back's comparison of the ledger's fields still applies.
- Every other check of `posted_verified` is unchanged at both moments. Among them: Tally's counters, a name that resolves to a master that existed before, a changed pre-image master, a target mark that did not move forward, a moved mark in another loaded company, and the ledger's name, parent, tax fields, GSTIN and opening balance.

**Rollback.** Reverting this amendment restores the 10 Oct wording, which the code since #2166 departs from on a later call. Nothing is written to the journal by this change.

## Amendment — 2026-10-31: the Sales qualification checklist (#2162)

Sales stays off: `LIVE_QUALIFIED_VOUCHER_TYPES` (`src-tauri/src/agent_import.rs`) lists Journal, Payment, Receipt and Contra. This amendment gathers in one list what is owed before the change that adds Sales to that list, with the evidence that exists at this date. **What is listed:** every item that this record or the voucher-writes reference (`docs/tally/TALLY_PROTOCOL_REFERENCE_VOUCHER_WRITES.md`, section 9.16) says is owed before Sales is qualified or switched on, or calls a blocker for it, and every item of #2162 and #1764. It adds no condition and decides nothing: each item stays owed where it is cited, and a proposal recorded only in an issue is named as a proposal. Markers are the protocol reference's own (VERIFIED, PARTIAL, UNVERIFIED; `docs/tally/TALLY_PROTOCOL_REFERENCE.md`, the marker table). "Owed" means neither measured nor built. Lab rows S1 to S14 are listed at the end. #2162 says each of its items is closed by a measurement or a build in its own pull request, or closed in that issue with the reason it is not needed, and that the qualifying change links #2162 and #1764.

**From #1764 (the 25 October amendment above).**
1. **A bill of the same name.** Owed. The 25 October amendment closes it by a read of the customer's open bills in the Sales admission, or by a lab measurement that Tally does not merge them with the read-back extended, and adds Sales to the list only after one of the two. Evidence: on the 7 October rehearsal a Sales New Ref stood as its own open bill (PARTIAL: answers held privately); a Receipt capture from an older book stored a repeated New Ref name as Agst Ref (`unit_a_optional_voucher_live.xml`, PARTIAL: the second voucher was optional and the request is not held); no committed capture holds a Sales invoice to a bill-wise customer. #1764's plan (its 29 October comment) proposes qualifying Sales first for customers that are not bill-wise, refusing a bill-wise customer with its own code; that refusal was not built then (the build refused only a customer whose bill-wise setting it cannot read, `invoice_party_bill_wise_unknown`), and the proposal would change the 25 October condition, so it is a decision for the change that qualifies Sales, recorded there. S3 is the lab set. **Update, 3 November 2026:** measured, and Tally merges in all three cases sent (the 25 October amendment's paragraph above; §9.16). What closes it now is a read of every bill of that name on the customer, settled ones included, or the refusal of a bill-wise customer. The refusal is built: the build refuses a bill-wise customer with `invoice_party_bill_wise_not_supported` before any write (`classify_sales_invoice`, `src-tauri/src/agent_import_invoice.rs:883`). No read of the customer's bills is built. Whether Sales is qualified on the refusal alone stays the decision of the change that qualifies Sales.
2. **The tax ledger's own rate.** Built for the shape measured (`tax_ledger_refusal`, `src-tauri/src/agent_import_invoice.rs:535`, #1513), on the rates listing captured unrestricted in `lab/1342-w16-answers` and, as the request the code sends since #1331, scoped in `lab/1640-scoped-hsn-answers` at `fe62bf95` (VERIFIED, one book each). Still owed, per #1764's plan: the refusal's tests run on rows built in the test, not on the captured listing that holds ledgers exercising it; a tax ledger whose own rate is right but whose GST details also carry a rate has no refusal of its own (none was seen in the captured listing, per that plan); and what a mismatch does to Tally's GSTR-1 status is not measured (S11, optional, since the refusal fails closed).
3. **The rehearsal's evidence label.** Partly done: section 9.16 marks the rehearsal PARTIAL unless marked, and the 25 October amendment says why; the 6 October amendment's "Qualification." paragraph carries the same marker, per #1764's plan (#2375). Still owed: that amendment's last step, that the change that qualifies Sales commits the answers it rests on as captured fixtures where that is possible.

**From #2162.**
4. **The post-dated read-back (#1578). Built.** Evidence: Tally reads a voucher marked post-dated by hand as `ISPOSTDATED` Yes on the GST status read (`lab/1342-w21b-answers` and `lab/1342-w21c-answers`, VERIFIED, one voucher). On the read-back request the post uses, with `ISPOSTDATED` added, the element comes back once, as a direct child, reading No, and the rest of the answer is byte-identical to the unchanged request's (`lab/1578-postdated-answers` at `d4323cea`, VERIFIED, one book). On 3 November an invoice keyed post-dated read `ISPOSTDATED` Yes once, as a direct child, on that request, and an ordinary invoice read No (`lab/2162-s1-answers` at `20ed166c`, VERIFIED, one voucher, TallyPrime 7.2; S1). Built (#2162): the read-back request (`render_invoice_readback_request`) fetches `ISPOSTDATED`, `status_of_voucher` decides from it, and a post-dated invoice is `gst_status_post_dated`; an answer without the element is `gst_status_not_reported`.
5. **The status read straight after a post.** Evidence: the read-back request the code renders returned the four status fields on `BP/26-27/0010`, read after later vouchers were keyed (VERIFIED, the `pilot-lab-invoice-readback-status` fixture); no capture shows the status at the moment the code reads it, straight after a post (UNVERIFIED; section 9.16, the paragraph on `0010`; S2). If the flags are not yet set then, every post ends in a stop, never a false pass.
6. **Bill-wise customers.** See item 1; S3 is the lab set. #2162 adds, from #1764's proposal, that bill-wise customers stay refused if S3 shows a settled bill's name merges, rather than gated on a whole-party voucher read. A settled bill is not open, so neither option of the 25 October amendment covers that result; which path then closes the risk is open. **Update, 3 November 2026:** S3b shows it does: the settled bill reopened for the invoice's amount. So, by #2162's rule, bill-wise customers stay refused in the change that qualifies Sales, unless that change reads the customer's bills of that name, settled ones included. The earlier-year invoice moved to item 14. The refusal is built (item 1).
7. **Switching on: a journal of its own, the recovery step, the tool text, the posting setting's label.** Owed (builds). Once Sales is on, an invoice record in the import journal makes an older release refuse the whole journal; the 6 October amendment requires the switching-on change to carry the recovery step, and the 25 October amendment says the release notes must say so. #2162 proposes giving Sales its own journal, as #1545 did for master writes, with a rollback note. The same 6 October paragraph owes the tool text and the schema's invoice object returning with the type. The amendment "2026-10-09: an invoice is posted natively or not at all, and what refuses a rebuild" owes the voucher posting setting's label naming invoices, since switching Sales on makes invoices depend on that setting (today, in `packaging/mcpb/manifest.json`, the setting's title names no voucher type and its description names Journal, Payment, Receipt and Contra). Already built, per that amendment: the build's guidance for a saved invoice names the posting route as the only route and tells the model not to import the file by hand. **Update, 3 November 2026:** the journal and the recovery step are decided, in the slice 4 amendment's bullet "A downgrade once Sales is on": one journal, with the recovery step and the release-notes text, and a test holding a Sales line to what `mcp-v0.7.0` reads. A journal of its own is kept there as the considered alternative. Still owed here: the tool text, the schema's invoice object and the posting setting's label.
8. **The divergent-invoice next step.** The text is corrected (`INVOICE_DIVERGENT_NEXT_STEP`, `src-tauri/src/agent_import_verification.rs:887`, #1913). **Update, 9 November 2026: measured, PARTIAL (one run): a re-save passes by trace; a re-save that changes an unread field also passes, the same gap as item 9.** Row 2162-RS (`lab/2162-rs-answers` at 8c24fe17; S4) saved a posted invoice again, unchanged, on Tally's screen. It kept its GUID and MASTERID and moved its AlterID from 69 to 70. Tally filled `VATEXPAMOUNT` on five legs and added `RATEOFINVOICETAX.LIST` on the two tax legs, both of which the read-back fetches and does not compare, and set `REMOTEALTGUID`, which it does not fetch. By the code's trace, a later verification finds the voucher by its span binding (GUID and MASTERID; the binding the post's own verification made and journaled, which is reused, not made again: a binding made for the first time after a save would find the span empty, since the save moved the AlterID above it), its entries match, and its read-back agrees with the voucher the same verification matched, so it reads confirmed. A test on the two captured read-backs pins the read-back half; the standard readback's own answer after a save was not read, so the attribution and entries half rests on the code alone. The "Accept ?" prompt the sheet allowed for did not appear: Ctrl+A saved with no prompt. The next step now says this. A divergent invoice corrected and then saved again is not measured.
9. **The buyer and consignee block.** Written since 8 October and stored as sent on one import (VERIFIED, one invoice); whether an invoice with the block and one without read differently in Tally's GST status and GSTR-1 view is owed (section 9.16, its "Not established" list; S5), with the party's mailing name read on its own or the ledger name justified, and the six fields added to the read-back or the gap accepted. **Update, 9 November 2026: the gap is accepted.** The read-back does not fetch the six fields. Four of them carry a value the read-back already compares: the three names are the party ledger's name (`PARTYLEDGERNAME`), and the consignee's state is the party's state (`STATENAME`). The other two are the constants India and Regular, and none carries caller text. Row 2162-BC (`lab/2162-bc-answers` at 9f36c30f, PARTIAL: one sitting, one book) found the six stored as sent for a registered and an unregistered customer, with the same GST status and GSTR-1 placement with and without them. A row that shows Tally storing one of the six differently from what was sent reopens this item.
10. **Several sales legs on one pair of tax heads.** Two lines are admitted: keyed two-ledger vouchers and one two-line import were measured on one book (section 9.17), and one two-ledger bill the build rendered (`BP/26-27/0010`) was imported and read back as built; three lines are refused. How Tally's GSTR-1 view splits the taxable value by heading code when two sales ledgers share one pair of duty ledgers is owed (UNVERIFIED; S6).
11. **Two invoices that differ only by their number.** The check before a post now recognises an invoice by its number; it has not run against Tally (UNVERIFIED). Owed, one variable each: the same figures under another number post; the same number is refused; a replay is refused; numbers that differ by case, spaces or leading zeros; a blank number's read-back (S7).
12. **The duplicate-number read's control, and the Sales type's own prevent-duplicates flag.** The flag is measured on Journal and Payment only (section 9.8; section 9.16 calls the Journal observation PARTIAL, seen once), not on a Sales type (UNVERIFIED). The amendment "2026-10-09: the Sales stop, and its release (slice 4)" calls it a blocker for switching Sales on, with a way to detect a number read that matches nothing without a standing control; the 6 October amendment owes the same in another form (the read gains a row it must always return, or the build admits only the measured release). Section 9.16 (the bullet on a control beside the duplicate-number read) owes, one variable each: that a Sales type with the guard on declines a reused number (**measured, 3 November 2026, #2162 row S4, PARTIAL:** it declines the number, and the number in small letters, in the answer, with no dialog; it does not decline the number with a leading zero dropped, and neither does the number read, so whether GST counts the two as one number is decided before any code; §9.16); the first post on a company with no invoice sent, and a post after a release; a second build controlled by it; the controlling invoice deleted by hand (refused as missing); a company with no voucher (mark 0) (these two are settled: see the updates below); and the cost of the extra read on a larger book (S8, S10). **Update, 9 November 2026: mark 0 needs no row.** A company that has never held a voucher omits `ALTVCHID` from the marks read rather than reporting 0 (observed live on TallyPrime 7.1, multi-user edition: the reference's section 11c.3, and `an_empty_book_omits_the_voucher_axis_and_keeps_the_master_axis` in `agent_company_checkpoint.rs`, which reads a captured marks answer with that element removed). Section 11c.3's census planner reads the same omission as a voucher count of zero; the build refuses it instead, so an invoice is never built on an empty book. Both readings hold for their own use. The build takes the marks through `pre_import_mark_of` (`src-tauri/src/agent_import.rs:190`; the invoice judge's size gate calls it at `src-tauri/src/agent_import_invoice.rs:2012`), which refuses an omitted mark as `empty_book_first_import`, with a next step of its own, before the number read or `absence_without_control` runs; `only_the_empty_book_parse_failure_is_named_distinctly` in `agent_import_tests.rs` pins that mapping. So a book with no voucher never reaches the control. The `Some(0)` arm of `absence_without_control`, which its unit tests pin, is reached only if Tally reports `ALTVCHID` 0, which has not been seen on any Tally. **Update, 9 November 2026: the deleted control and a second Sales type are measured, PARTIAL (one run).** Row 2162-KC (`lab/2162-kc-answers` at e3c2bd1f) found that a control deleted on Tally's screen leaves no row in the month read. It also found that prevent duplicates is per voucher type: a number held by another Sales-class type is stored again, and the month read returned it as Sales class (section 9.16). By the code's reading (no build ran in the row), the deleted control reads as missing and the build is refused (`invoice_number_control_missing`), and only ComplyEaze Bridge's number read, which ignores the type name, refuses the other type's number. A test on the captured month read, which pins that refusal where the month read is built, follows #2423 and is not yet committed. Still owed: the first post on a company with no invoice sent, a post after a release, a second build controlled by it, and the cost of the extra read on a larger book.
13. **A control Tally still shows.** `invoice_number_control_missing` while Tally still shows the controlling invoice (the number read does not work on that book) has no release path; the slice 4 amendment calls it a blocker for switching Sales on, needing a person's confirmed way to drop a control, in the same kind of dialog. Owed (a build).

**Also owed in section 9.16 and the 6 October amendment, not listed in #2162.**
14. **A number used in an earlier financial year.** The number read is by financial year, so such a number is admitted, and a type whose series prevents duplicates may then decline the import (PARTIAL, the rehearsal). Owed: establish which, and refuse at the build what Tally would decline (S3 isolates it).
15. **The customer's party type.** Not read, so a customer in a special economic zone or a deemed export is taken as an ordinary supply. Owed: read it and refuse anything but the ordinary type (a build, on a captured ledger row; S9).
16. **The company's own registration.** Read since the build reads the company's tax units (section 12a.19). The company's GST flag is **measured, 9 November 2026, #2162 row 2162-GY, PARTIAL:** turned off, the company object's `ISGSTON` reads `No` while the tax units stay `Regular` and in force; the build refuses an invoice unless it reads `Yes` (`invoice_company_gst_off`, `invoice_company_gst_unstated`; section 12a.19). Owed: several registrations, an inactive or composition registration and a changed GSTIN as Tally writes them, and a voucher type bound to one tax unit (S9). **Update, 9 November 2026 (code reading, with row 2162-RU, `lab/2162-ru-answers` at c7b14084, PARTIAL):** a voucher type bound to one registration on Tally's screen is written in `DEFAULTGSTREGISTRATION`; `TAXUNITNAME` stayed `Any`. The build reads none of the Sales type's registration fields (`DEFAULTGSTREGISTRATION`, `TAXUNITNAME`, `LASTGSTTAXUNIT`, `ALLOWMULTIPLETAXUNITSPERSERIES`). A book with two registrations is refused as `invoice_company_registration_ambiguous` before a type's binding could matter, so reading the binding is #2464.
17. **One run of the qualifying head end to end.** The 6 October amendment owes, before the type is switched on, one run of the qualifying head itself, since the rehearsed build was the core plus one line (S12).
18. **Two element sets never posted.** The 6 October amendment owes them before the type is switched on: a registered customer that is not bill-wise, and a round off on the debit side (UNVERIFIED; S13).
19. **Where Tally's GSTR-1 places a posted invoice.** The 6 October amendment owes the placement under B2B and B2C, which the rehearsal's company could not show; section 9.16 records that Tally's report counted the month's vouchers as uncertain and gave the company's registration details as invalid or not specified (the 8 October amendment: the cause was not isolated) (UNVERIFIED; S14). **Update, 9 November 2026: the placement is read for both kinds of customer, PARTIAL (a screen read each, one book).** On a company whose registration is valid, an imported invoice to a registered customer was counted under B2B (`lab/2162-s13a2-answers`), and the build's invoice to an unregistered customer, `BP/26-27/0010`, under B2C (Small) Invoices - 7 on its place and rate, in two runs (`lab/2162-m1-answers` Part B, `lab/2162-b2c-answers`). Row 2162-SC (`lab/2162-sc-answers` at 87963e77) changed only the state code of the company's GSTIN: GSTR-1 then counted 32 of the month's 39 vouchers as uncertain, under "Mismatch in GST Registration Details between the GST Registration master and the transaction". Whether that is the rehearsal company's cause is not established: the rehearsal's message was given as invalid or not specified. Not explained: GSTR-1 counted 39 vouchers for the month where the month read holds 40 rows (SC's status dialog gave 39 for the current period and 40 for all periods).

**In section 9.16's "Not established" list but not marked owed there** (named so the cut is plain, not added here): the duplicate-number read outside the measured release and licence mode, and its cost and that of the read-back on a large book; a customer whose GSTIN is only in the ledger's flat field (refused); an unregistered customer's own state; the elements written that no read-back compares beyond the six of item 9; the tax check's reach, including a rate row that changes during the year (which the 25 October amendment ties to item 2); a company with several registrations, and its `STATENAME`; the rates read's scope and its case-twin limit (#1331); a blended bill and a bill at two rates (refused); unequal tax heads (refused); e-invoicing (outside what is posted); the invoice's masters inside the endpoint queue (#1337), built since 10 October and never run against Tally; a keyed invoice or a raw import (S2) does not exercise it, only a post through a build that admits Sales does, and on master every Sales build and post is refused, so a row exercises it only on the qualifying head (S12) or on a local build with Sales added, as S4, S7 and S8 need (the 7 October rehearsal predates it); and any other release, licence tier or rate. Whether each is accepted or measured is not decided here.

**Lab rows still needed** (their designs are this amendment's proposals; each on a synthetic company, one variable at a time, every request and answer captured whole; a write row backs the book up first and puts it back after):
- **S1** (done 3 November, item 4) (a write, one voucher): post one invoice and mark it post-dated by hand, or key one post-dated; read it with the read-back request that adds `ISPOSTDATED`; record that the element reads Yes once.
- **S2** (a write, one invoice; a raw request, no build): import one invoice and send the status read-back within about one second, again at five seconds and again at sixty; the first must equal the later ones (#2162: if it does not, the post must wait or re-read).
- **S3** (writes): a bill-wise debtor and one control invoice; then the same bill name arriving from an earlier-year Sales invoice (with a control that is not bill-wise), from an opening bill, from a Journal and from a settled bill; and a number used in an earlier financial year on a type that prevents duplicates.
- **S4** (a write, then a person's save): post an invoice, save it again unchanged on Tally's screen, verify it; record the verdict and both AlterIDs.
- **S5** (writes): on a company whose own registration is valid, one invoice with the buyer and consignee block and one without, for a registered and an unregistered customer; the six fields read natively after each import; the party's mailing name read on its own.
- **S6** (a write): two sales ledgers on one pair of tax ledgers; Tally's GSTR-1 view by heading code, captured if Tally exports it, else transcribed and marked PARTIAL.
- **S7** (writes, one variable each): the cases of item 11.
- **S8** (writes, one variable each): the control cases of item 12: a reused number on a Sales type with the guard on; a first post with no invoice sent; a post after a release; a second build controlled by it; the controlling invoice deleted by hand; a company with no voucher.
- **S9** (reads): a customer ledger's party type (special economic zone, deemed export); the company's GST flag and a company with GST off holding a Regular unit (measured, row 2162-GY; item 16); several registrations; an inactive or composition registration; a changed GSTIN; a voucher type bound to one tax unit.
- **S10** (reads, timed): the number read, its control and the read-back on a book above the voucher-mark bound.
- **S11** (writes, optional): two invoices with the same figures, one with tax ledgers at 2.5 percent and one at 9 percent; their status flags compared.
- **S12** (a write): one run of the head that qualifies Sales, built from that head, end to end on a synthetic company: build, approval, post, read-back and verification of one invoice.
- **S13** (writes): one invoice to a registered customer that is not bill-wise, and one with a round off on the debit side; each read natively after the import.
- **S14** (writes and a read): on a company whose own registration reads valid, one invoice to a registered customer and one to an unregistered one; Tally's GSTR-1 view for the month, captured if Tally exports it, else transcribed and marked PARTIAL.

Rollback: none needed; this amendment changes no code.

## Amendment — 2026-10-31: several ledgers in one request (#690)

#2181 (Part of #690) lets one approved request create two to 10 ledgers. This amendment replaces the limit "One ledger per request" of the 30 Oct amendment (the master mark step on a later call), and says how conditions 3 and 4 of the 10 Oct amendment (master writes through the one approved path) read for a batch of N ledgers. A batch of one is rendered, approved and judged exactly as before.

**The batch rule.** A request's ledgers are one `LedgerCreateBatch` (`src-tauri/src/tally/ledger_create_item.rs`), the only type that renders a ledger request: one import envelope holding each item's `Create` message, in order. Its constructor refuses, before anything is saved or sent:

- an empty batch, and one of more than `MAX_LEDGERS_PER_BATCH` (10), the largest batch measured and the owner's ceiling of 29 Oct 2026;
- items under different parent groups (`master_batch_mixed_parents`), because the read-back reads one parent's ledgers;
- two names Tally might take for one master (`master_batch_names_may_be_one_master`), by the masters journal's own name rule (`MasterNameKeys`), because in one request the second would alter the first.

A stored batch is admitted through the same constructor again before it is sent, and one that no longer admits is refused (`master_batch_invalid`). Conditions 1 and 2 run as for one ledger, over every name of the batch. One approval covers the batch: the dialog lists every ledger, and on Windows a box not wholly on the screen is refused with nothing approved (`master_review_too_large`).

**Condition 3 for N ledgers.** Every check of `posted_verified` passes only when it passes for each ledger of the batch.

- **Straight after the POST.** Tally's counters must show `CREATED` N and `ALTERED` 0, each name must resolve to a master that did not exist before, and the target company's mark must have stepped by exactly N. Any other step is `reconciliation_required` with `target_mark_step_not_one`, unless an earlier state applies, as for one ledger.
- **On a later call.** The ledgers' `ALTERID`s must be exactly the intent's mark plus 1 to N. They are compared as a set, not in request order: both lab rows below saw request order, but the order would catch no ledger the set misses, and it is measured on one book and one release. An `ALTERID` above the mark plus N keeps the batch open with `ledger_altered_since_create`; any other mismatch with `ledger_alter_id_not_after_intent`. A ledger not found leaves the step unchecked, which blocks `posted_verified`.

**Condition 4 for a batch.** A name of the batch that another person creates in the window is overwritten in place, as for one ledger. Inside a batch, L0 measured what that write looks like (TALLY_PROTOCOL_REFERENCE §9.4k): a request of three holding one existing ledger counted `CREATED` 2 and `ALTERED` 1, the existing ledger kept its GUID, the mark stepped by three, and every master the request wrote took the mark's next value in request order, the altered one included. So the overwrite does not change the step of Bridge's own request; the other person's create is what moves the mark one further.

- **With Tally's counters on file**, the `ALTERED` counter gives `posted_into_existing_master`, naming that master against its item. A name that resolves to a master that existed before does the same.
- **With the answer lost**, the other person's create comes between the intent's mark and the request, so the batch's `ALTERID`s run from the mark plus 2 to the mark plus N+1, and the batch stays open with `ledger_altered_since_create`. This follows from §9.4j and §9.4k; the case itself is not measured.

The owner's acceptance of condition 4 carries over unchanged: the overwritten ledger's earlier values were never read, so nothing can restore them.

**A lost answer, and the absent states.** A batch of more than one whose answer from Tally was lost is never `posted_unattributed`: that state places one ledger by `FirstChangeAfterIntent`, and a batch stays open for a person instead. `confirmed_absent` and `confirmed_absent_after_change` need every name of the batch absent, with their other conditions unchanged. Without Tally's counters, a name that resolves to a master that existed before, or another loaded company's moved mark, places no ledger of the batch that reads absent, and that ledger's create may still be waiting in Tally. So a batch of more than one with no counters on file and any name absent is not settled by either: it stays `reconciliation_required` with `batch_ledger_absent_without_counters`, holding every name, where a batch of one still reads `posted_into_existing_master` or `master_write_located_elsewhere`. The verdict takes this from one type (`WriteLocated` in `agent_master_verdict.rs`), not from a condition at each step.

**What it rests on.**

- **L0** (`lab/690-batch-ledger-create-l0-answers` at `078db03e`; TALLY_PROTOCOL_REFERENCE §9.4k): three new ledgers in one request counted `CREATED` 3, the mark stepped by three, and the ledgers took the next three `ALTERID`s in request order; the request with one existing name, as above. PARTIAL: one sitting, one synthetic company, licensed TallyPrime 7.2 Silver.
- **L0b** (`lab/690-batch-ledger-create-l0b-answers` at `5efb36d4`; §9.4k): ten new ledgers in one request counted `CREATED` 10 and nothing else, the mark stepped by ten, and the ledgers took the next ten `ALTERID`s in request order; every master read before kept its GUID and `ALTERID`. PARTIAL: one sitting, the same company and release.
- **The verdict's tests replay those captured values** (`agent_master_verdict_tests.rs`): the batches of three and of ten read `posted_verified`, and the request with one existing name reads `posted_into_existing_master`, naming that ledger against its item.
- **Where a written ledger's `ALTERID` lands on 7.2.** L0 and L0b are also the first 7.2 readings of it for a gateway ledger `Create`: at the mark's next value, the placement the 30 Oct amendment's later-call check takes from 7.1 (§9.4j). For ledger `Create`s on this book and release, PARTIAL, they answer that amendment's open question on 7.2. An alteration on its own is not covered.

**Not measured.**

- The live row through this build (L1): ledgers prepared, approved and posted through `post_ledger_creates`, then the same call again.
- The ten-ledger box on Windows: 27 lines, against 9 for one ledger. Whether it fits the lab's screen has not been tried; until it has, a box that does not fit is refused with nothing approved.
- A batch with a name another person creates in the window (the reasoning above).
- Request order on another book or release, a repeat of either sitting, ledgers of other kinds or parents in one request, Gold, Education and other releases.

**Rollback.** Reverting #2181 restores the one-ledger limit. The journal's format does not change: it already held one entry per item, now each with its own GUID, so a build from before #2181 still reads the file.

## Amendment — owner decision, 2026-11-05: the port locks across a Store package's boundary (#1584)

On a Microsoft Store install of Claude Desktop, Windows keeps the files a process started inside the package creates under `%LOCALAPPDATA%` in the package's own copy (measured for processes started from a shell inside the package, PARTIAL; the extension itself is not measured), so before #1641 a ComplyEaze Bridge process outside the package could take a Tally port's locks in another folder from the extension's (#1584). The cross-process lease of clause 8's map, the snapshot lease and the wire lock (#697) then serialised nothing between the two.

**What is built (#1641).** Each port lock is a set of files taken all or none (`src-tauri/src/local_files/lock_set.rs`). On Windows the set is the old file under `<LocalAppData>\Bridge\agent` first, then one under `.complyeaze-bridge\coordination` in the profile folder (`FOLDERID_Profile`), which Windows does not redirect (`local_files::paths::coordination_roots`). Every acquisition is a try-lock, and a busy file releases every file already taken before any pause. Elsewhere there is one root.

**Decided: the AppData lock is kept for good on Windows** (the owner, 5 Nov 2026). It is not dropped on a version condition:

- a build cannot measure which version runs on the other side of the package boundary;
- an earlier build on the same side takes the AppData lock alone, so dropping it would split a pair that shares it today.

The cost is one more open and lock per acquisition. An earlier unpackaged build and a newer packaged one still meet in different AppData folders: the profile lock does not reach that pair, which stays split until the earlier build is updated.

**Why no Store sitting is owed.** None is owed while only the extension ships (the owner, 5 Nov 2026). The split needs a second Bridge process outside the package on the same PC, the desktop app installed normally or `bridge_mcp` run from a plain shell. A machine running only the extension takes every lock inside the package, in one folder; this rests on the redirect premise above, which is unverified for the extension's own process. The contention rows against such a process (the extension against it both ways; the lease and snapshot lease as well as the wire lock; two shared holds; a no-holder control; the lock files created first by each side in turn) are owed if a second process ships beside the extension.

**What it rests on.** `lab/1584-msix-paths-answers` at `7c330007`, on one Store install, with the published 0.7.0 `bridge_mcp` (which contains #1641) and not the extension itself: the in side started from the lab session's shell, the out side through WMI. The in-side processes carry no package identity, yet their new AppData files were redirected. The profile wire lock refused the other side's request in both directions (`tally_endpoint_busy`), and the AppData wire lock alone stayed split. The dispatch lease has identity evidence, not contention rows: its profile file is one file from both sides, and its AppData file existed only in the package copy (no out process created one). The snapshot lease takes that file shared; its own `.snapshot.lock` was absent at the port measured. PARTIAL: one PC, one run.

**Not measured.** An actual overlap before #1641 (the split is shown by a holder of the AppData file alone, not by a build from before #1641, and the overlap it allowed is not measured); whether the extension's own AppData files are redirected; the extension as Claude Desktop starts it as an acquirer; whether a server Claude Desktop starts from a config entry also runs inside the package; whether the direct installer is also MSIX-packaged.

**Rollback.** This amendment changes no code. Reverting #1641 restores one lock folder, and with it the split on a Store install.

## Amendment — 2026-11-09: the invoice number is read a month at a time and compared as folded (#2162 item 11)

**What changes.** The duplicate-number check no longer asks Tally to filter by the invoice number. It reads every voucher of the invoice's financial year, one calendar month per request, with the same fetch list and Sales-class compute as before and no number term (`render_invoice_window_numbers_request`, `src-tauri/src/agent_import_invoice_wire.rs`). The program then compares each month's Sales-class numbers with the invoice's. Two numbers are the same when they are equal after ignoring case and the leading zeros of each run of digits (`folded_number`). That is the leading-zero rule decided on #2162 on 4 November 2026. The first month that holds the number refuses the build, as `invoice_number_already_used`, or `invoice_number_already_used_with_irn` when one of that month's holders carries an IRN.

**Why.** Tally's own filter and duplicate guard ignore case but not a dropped zero (row 2162-S4), so they cannot be asked whether two numbers fold to the same one. One read of the whole year did not fit the transport on a dense book (row 2162-S6: 83.7 MB, 44 s). Read a month at a time, every dense month answered in under 15 s and 24 MiB, and the months' rows equalled the year's (row 2162-S7, VERIFIED, one book). On the pilot book the twelve month answers equalled the year read element for element, and two reads of each month were equal (row 2162-M1, part A, VERIFIED, one book).

**The control.** A control dated inside the year is looked for in its own month's answer. A control dated outside the year gets one more read, of its own month. The invoice number never enters a request now. It is still parsed into the invoice alphabet once, and refused as `invoice_number_invalid` before any read.

**Not changed.** The check still covers one financial year (item 14 is still owed). The fold is the decided rule, not a measurement of what Tally treats as the same number: item 11's cases still need their live row (S7).

**Rollback.** Revert the change. The single filtered read returns, and with it the dropped-zero miss of row 2162-S4.

## Amendment — 2026-11-09: a control Tally still shows (#2162 item 13)

**Replaces.** This replaces one sentence of the slice 4 amendment's bullet "Not changed, and owed", which item 13 repeats. The sentence says the case "needs a person's confirmed way to drop a control, in the same kind of dialog". There will be no drop. This contradicts that remedy; it does not narrow it. It was decided under the owner's delegation of 9 November 2026. A review against it returned AMEND, because it contradicts the remedy the owner chose. The owner ratifies it before Sales is switched on.

**Why.** Since item 11's amendment above, the control is checked inside its own month's answer. The control is an invoice whose batch reads `posted_verified`: `verify_import` found that voucher with that number and date. If that month's answer still has no Sales row with that number and date, the month read has missed a row Tally holds. Every number checked against that read is then unproven, not only the control's. A released batch is different: it is unverified, so it says nothing about the number read, and dropping it as the control loses no evidence. Dropping a verified control would discard the one piece of evidence that the read fails on this book, and would let the next build trust that read. So `invoice_number_control_missing` stays a refusal, and no person can override it.

**What the refusal carries.** The refusal's `detail` is still the control's batch. Its `control` object adds:
- the control's number and date as the journal stores them;
- the number of Sales rows in the answer that should have shown it;
- whether that answer held the control's voucher GUID under another number, date or type (`guid_in_answer`: the row as it reads, `not_seen`, or `not_recorded` when the journal holds no single bound GUID for the batch).

The GUID comes from the batch's post-span binding. The month answers carry each voucher's `GUID` although the fetch list does not name it (the captured `pilot-lab-number-*` answers). This keeps the cause measurable: a miss of one voucher can be told apart from a read that misses rows.

**What the person can do.** The next step first runs `verify_import` on the control's batch: a batch that no longer reads verified is no longer a control. If it still reads verified, the step says that ComplyEaze Bridge cannot check invoice numbers on this company at present, that repeating the build does not clear this, and that an update of ComplyEaze Bridge can. Until then the user enters this company's invoices in Tally, where Tally's own duplicate-number check is the only one. The step never suggests editing or deleting the control invoice.

**Not closed yet (UNVERIFIED).** "A miss means the read failed" is an argument, not a measurement. Item 13 closes only after a live row of the month read covers misses that are specific to one voucher, and finds each control:
- number shapes: case, leading zeros, and the characters the invoice alphabet admits;
- a control in another series or Sales-class voucher type than the new invoice;
- an optional control and a post-dated control;
- a control dated on a month's first or last day, and on the book's first day.

If any such miss is found, the drop question reopens. Item 12 stays open: a company with no verified invoice still has no control.

**Rollback.** The refusal is unchanged in kind. Reverting removes the `control` object and restores the earlier next step.

## Amendment — 2026-11-09: Sales switched on in code, held as a draft (#2162)

**State at this change: Sales is in `LIVE_QUALIFIED_VOUCHER_TYPES` (`src-tauri/src/agent_import.rs`), and the change that adds it stays a draft.** The paragraphs above that say "Sales stays off" describe the tree at their own dates and stand. This amendment records what the switching-on change does, what it rests on and what is still owed, by the numbers of the 31 October checklist. It closes no owed item. The change leaves draft only when each item under "Still owed" is closed by its own measurement or build, or the owner accepts it in writing in #2162.

**What the change does.** It adds one entry, `VoucherType::Sales`, to the list, and changes the text that names the list. Every guard on an invoice was built earlier and is keyed on the voucher being an invoice:

- the type must be on the list at the build and again at the post (`refuse_unqualified_types`);
- the build refuses an invoice while posting is off (`invoice_post_not_enabled`);
- an invoice is alone in its batch (`invoice_one_per_batch`, `voucher_type_shapes_mixed`), at the build and on the saved batch;
- the Sales type's one series must read Manual with prevent-duplicates Yes (`resolve_voucher_type`), at the build and again on the answers read before the post;
- the number control (`invoice_number_control_missing`) sits in the judge that the build and the post share;
- a renumbered invoice is never read as verified. The read-back finds an invoice by its number, so under the default identity (`InvoiceIdentity::ByNumber`) one stored under another number reads as absent; only a match by figures (`ByNumberOrFigures`, used beside an unsettled batch of the same figures) reaches the `voucher_number` comparison. No test sends a renumbered row through the read-back.

The desktop's post still admits one Journal only (`PostScope::JournalOnly`, refusing an invoice as `import_post_requires_one_journal`).

**Evidence: PARTIAL.** The rows behind the switch are on synthetic books and one TallyPrime release (section 9.16 of the voucher-writes reference), and `voucher_schema` says so in its rule on Sales. In particular, a Sales type that numbers automatically stored an imported invoice under its own next number, and the answer did not say so (PARTIAL; #2436 writes it into section 9.16). The series check above refuses such a type before any request, so no further guard is added for it.

**Item 7 (switching on).** Done here, except the ruling below:

- the tool text and the schema's invoice object name Sales;
- the posting setting's title is unchanged, and its description names Sales invoices;
- the change-list entry carries the downgrade paragraph that the slice 4 amendment prescribes, which is the recovery step.

The owner's ruling on the setting's new description (Terms of Use 9.2) is owed.

**Still owed, by item.**

- **2.** Tests on the captured rates listing; the GST-details rate case; S11.
- **3.** The answers this change rests on, committed as captured fixtures where possible. This change commits three of them: row 2162-S9b's ledger read (item 15) and row 2162-RS's two read-backs (item 8).
- **8.** Measured, PARTIAL (row 2162-RS): a re-save that changes an unread field passes (as item 9); a divergent invoice corrected and then saved again, and the standard readback's own answer after a save, are not measured.
- **9.** Closed: the gap is accepted (row 2162-BC).
- **10.** How the GSTR-1 view splits the taxable value.
- **11.** The month-at-a-time number read (#2423), a replay, and a blank number's read-back.
- **12.** The type's guard is measured on two Sales types of one book, `BRIDGE PILOT LAB`, each declining a reused number in the answer with no dialog (PARTIAL, one release): row S4, 3 November 2026, on the type keyed for the rehearsal (section 9.16); and row 2162-KD, 9 November 2026, on a type keyed with Manual numbering and prevent-duplicates Yes in its own sitting, where a fresh number was stored as sent and the same number sent again gave `CREATED` 0 and `EXCEPTIONS` 1 with no `LINEERROR` (`lab/2162-keyed-dup-answers` at `b9886b6a`). A number held by another Sales-class type is stored again, so only the number read refuses it, and a deleted control leaves no row and reads as missing (row 2162-KC). A book with no voucher is refused at the mark read (`empty_book_first_import`), so mark 0 needs no row. Owed: the first post on a company with no invoice sent, a post after a release, and a second build controlled by it (S8).
- **13.** A release path for a control Tally still shows (#2423), and the owner's ratification.
- **14.** A number from an earlier financial year: a row, then a build refusal.
- **15.** The customer's party type: measured, PARTIAL (row 2162-S9b, with the screen's fields from row 2162-S9a's second sitting, 9 November 2026, `BRIDGE PILOT LAB`, one release). Tally keeps it as the registration type of a dated registration entry. Choosing `Regular - SEZ`, one of the types the ledger's list offers, added a second entry dated from Tally's current date at the save and left the earlier `Regular` entry as it was. The build reads the entry in force on the invoice's date and admits only a type reading exactly `Regular` (`invoice_party_not_regular` otherwise). So an invoice dated on or after the new entry is refused, and one dated before it is built as the ordinary supply the earlier entry records. A test reads the captured ledger row (`lab/2162-s9b-answers` at 6c80eb43, byte for byte as captured) at three invoice dates: before the first entry it is refused as not in force, on 14 September 2026 it is admitted, and from 15 September 2026 it is refused as not Regular. `Regular-Deemed Exporter` and `Regular-Exports (EOU)` are offered but were not saved in any row.
- **16.** The rest of S9.
- **17.** One end-to-end run of this head (S12).
- **18.** A registered customer of another PAN.
- **19.** Why the rehearsal's company read its registration as invalid, and a buyer of another PAN.

Items 1 and 6 are closed by a refusal at the build (#2321). Item 4 is done (#2307). Item 5 is done, PARTIAL (#2379).

**Rollback.** Remove the entry. Sales is then refused again before any request. A journal that already holds an invoice record stays readable by this release and by any later one.

## Amendment — 2026-12-05: Purchase on the live list (#628)

**State at this change:** `LIVE_QUALIFIED_VOUCHER_TYPES` (`src-tauri/src/agent_import.rs`) lists Journal, Payment, Receipt, Contra, Sales, Credit Note, Debit Note and Purchase. With posting on, a caller can build and post one GST Purchase, alone in its batch, by approval only. The paragraphs above that describe a shorter list describe the tree at their own dates and stand.

**Scope.** A Purchase is built only into a type numbered Manual with duplicates prevented; from a supplier registered Regular in the company's own state, so with CGST and State Tax and no IGST; from a supplier whose ledger is not bill-wise; and for a supplier's bill dated on or before the Purchase, in the same financial year. Every other shape is refused before any write, at the build and again at the post.

**Evidence: narrower than Sales.**

- One Purchase posted end to end, PARTIAL (one run, 5 December 2026, lab branch `lab/2026-12-05-proof-rows` at 3524d7d8d, folder p2; a source build of master a0d2940ef on TallyPrime 7.2 Silver, synthetic `BRIDGE PILOT LAB`). One GST Purchase built by ComplyEaze Bridge was posted through `post_import` and read back `posted_verified`. A rebuild of the same supplier's bill was then refused `purchase_supplier_bill_already_booked` before any write. A later `gst_status` read showed it included, not uncertain.
- The supplier-bill month read sends, byte for byte, the request of lab row 628-C0b R1.
- The size bound per voucher past which a busy month is not read whole (it is read by the supplier's ledger only, or refused when it cannot be) is PARTIAL: one small lab book. Of the two large lab books, the one at voucher mark 29,900 is within the 30,000 voucher-mark cap (`INVOICE_MAX_VOUCHER_MARK`, #2740), and a Purchase built on it on 9 December 2026 had all 12 of its months past the bound (see the next amendment); the one at 30,168 is still refused at the cap before any month is checked.

**Downgrade.** Once a Purchase batch is saved, `mcp-v0.8.0` and any older release refuses this computer's import journal: its voucher type enum has no Purchase. This follows from that release's source and was not run. The change-list entry names the recovery.

**Rollback.** Remove the entry. A Purchase is then refused again before any request, and a saved one is not posted. A journal that already holds a Purchase record stays readable by this release and by any later one.

## Amendment — 2026-12-05: a busy supplier-bill month read by the supplier's ledger (#628)

**Decision.** A month of the supplier bill's year that its number read predicts past the read budget is no longer refused outright. It is read with the released ledger-scoped window request instead, the one the `outstandings` party detail sends (#1356), keyed by the month. No new request shape is added. The control is restated for what is read: each row must fall in the month, be tied to the supplier, and appear in that month's number read, which gives its class. The month is still refused as `purchase_supplier_bills_not_checked` when that read is too large or too slow, when its answer is a failed answer or is cut short, or when the supplier's ledger name cannot be sent in it (`LedgerScopeName`). A lost connection (`tally_connection_failed`) or a response the transport cuts short (`response_truncated`) fails the build under its own code instead, as it does for the whole-month read. The build, the post and the approval window name each such month, and the approval line says first that a copy there may be missed.

**What it can miss in those months.**

- A copy under another ledger tied to the supplier only by its GSTIN.
- A copy under another ledger of the same supplier with no GSTIN.
- A copy whose bill number only the bill date would match, because the read carries no bill date.
- Anything the `Vouchers : Ledger` collection leaves out.

A copy that is found is refused as possibly booked, never as booked. A well-formed answer with no row is taken as a month with no copy: whether the read returned every voucher of the ledger is not checked.

**Evidence.** PARTIAL: one synthetic book, one supplier, one run on 9 December 2026 (protocol reference §9.16; lab branch `lab/2026-12-06-cap-raise-rows` at e2398049b, folder `g`). All 12 months of the bill's year were read by the supplier's ledger only. The build found a copy of the bill entered by hand and was refused, a bill with no copy was built, posted and verified, and a second build of that bill was refused. Both copies were under the supplier's own ledger. Still owed: the ledger read of one month for a supplier that is a small share of a dense month, set against the book-wide read of that month; an optional and a cancelled voucher in that ledger; and a name that matches no ledger.

**Downgrade.** A saved Purchase with a ledger-only month carries `supplier_ledger_months` in its observation. That field is written only when it holds a month. `InvoiceObserved` denies unknown fields, so a release without this change, 0.9.0 included, can refuse an import journal that holds such a Purchase. This follows from the source and was not run. The change-list entry names the recovery.

**Rollback.** Revert the change. A busy month is then refused before its read, as before. A journal already holding a Purchase with a ledger-only month meets the downgrade above.
