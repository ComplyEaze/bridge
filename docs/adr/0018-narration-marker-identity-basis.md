# 0018 — The narration marker as an identity basis for voucher presence

- Status: Accepted
- Date: 2026-09-11
- Amends: [0017 — Voucher presence authority](0017-voucher-presence-authority.md)
- Depends on: [0016 — Master binding authority](0016-master-binding-authority.md)

## Context

ADR 0017 gives presence two bases for `Present`: a Tally-assigned `REMOTEID`
read back on a previous visit, and a manual voucher number unique on both
sides. Both are real, and **neither reaches the case Bridge is uniquely placed
to answer**: *did I write this voucher myself?*

- `REMOTEID` does not reach it twice over. §3.3a verified Tally **overwrites**
  the attribute, so the client key Bridge sent is not what comes back; and the
  qualified `vouchers` read profile does not `FETCH REMOTEID` at all, which is
  why every proposal carrying one currently returns
  `RemoteIdEvidenceUnavailable` rather than an answer.
- A manual voucher number is the *operator's* series. It says nothing about who
  posted the voucher, and under `Automatic` numbering it does not exist.

Meanwhile Bridge already writes an identity into a field Tally does not own.
Every import appends `[BRIDGE:<identity>]` to `NARRATION`; the qualified
`vouchers` profile already fetches `NARRATION`; and §9.8's batch-identity
observation records readback retaining that attribution across a round trip,
with the `REMOTEID` and the narration marker deriving from the same value.

So the channel exists, is already written, is already read, and has live
evidence behind it — and presence does not use it. That is the gap this ADR
closes.

### The hazard that shapes the whole contract

The marker is **not** the caller's transaction label. It is
`SHA-256("bridge.mcp.import.v1", batch_id, txn_id)` truncated to a UUID, where
`batch_id` is a random v4 UUID persisted per batch. That derivation exists
precisely because a caller's transaction label is, in the import module's own
words, "commonly reused" — §9.8 records a second batch reusing an earlier
caller label, and the domain-separated digest is what stopped the two colliding.

But the scheme field is `Option<ImportIdentityScheme>`, and `None` means an
older file whose marker is **the raw caller label**. Bridge never rewrites a
saved file, so books in the field can hold both kinds. A bare label like
`txn-001` is not unique across batches, and treating one as an identity would
match a proposal against an unrelated voucher from an unrelated import — a
false `Present`, which drops an invoice silently. That is the exact failure ADR
0017 exists to prevent, and it is reachable by *adding* this basis carelessly.

## Decision

### 1. The proposal's marker is derived, never accepted

A caller does not hand presence a marker string. It supplies the `batch_id` and
`bridge_txn_id` of the import it is asking about, and the adapter derives the
marker with the **same `import_identity` function the writer uses**. One
derivation, one place, no second implementation to drift.

This is not ceremony, it is the whole safety argument. A derived marker is a
digest over a random batch UUID, so it cannot equal a legacy caller label
except by deliberate contrivance. Accepting an arbitrary marker string would
let a caller pass `txn-001` and match a legacy voucher from an unrelated batch.
The input shape is what makes the hazard in the Context unreachable, rather
than a validation rule that has to be remembered.

### 2. Extraction is the adapter's job; the crate compares opaque strings

`[BRIDGE:<identity>]` is a **Bridge writer convention, not a Tally fact**, and
`bridge-tally-core` is the portable contract layer. So the adapter extracts the
marker from the observed narration and the crate receives an opaque string it
never parses.

The second reason is cost. An opaque string is hashable, so the book index is
built once and every proposal is a lookup. Extraction inside the crate would
mean a substring scan of every narration for every proposal — the shape of
allocation this contract has already had to correct twice.

### 3. One marker, and it must be identifying

A book voucher yields an identity marker only when its narration carries
**exactly one** well-formed `[BRIDGE:…]` occurrence *and* that occurrence is a
UUID of the version the writer stamps. Everything else — two markers, a
malformed one, or a well-formed legacy caller label — yields **no identity**.

Both halves fail closed, for different reasons. Two markers mean the voucher
claims two imports, which is the middle case ADR 0017 forbids resolving; the
import path already treats it as an error (`import_verification_tag_ambiguous`)
rather than taking the first. A non-UUID marker is a legacy-scheme write, and
§1 is exactly the reason it must not decide.

The **version** is checked and not only the spelling, because a transaction
label may legally *be* UUID-shaped: `valid_txn_id` admits hex and hyphens, so a
legacy-scheme write could carry a canonical v4 and a spelling check alone would
have called it batch-derived. `import_identity` builds through
`Uuid::Builder::from_custom_bytes`, which stamps version 8 and the RFC 4122
variant, so requiring those rejects the whole impersonable class rather than
the fraction of it that happens to look wrong.

Such a voucher is still a Bridge write, and losing that fact silently would be
its own defect. So the window reports `unidentified_bridge_writes`: a count of
rows carrying a reserved marker that could not identify one. Its well-formed
occurrences remain **non-decisive** `SharedNarrationMarker` candidates. An
occurrence on a different voucher conflicts with a manual-number, `REMOTEID`,
or identifying-marker selection rather than being discarded; an occurrence on
the selected voucher decides nothing by itself. Neither case can promote the
ambiguous narration to identity.

The core accepts at most 64 raw occurrences from one ambiguous narration before
cloning any value, then admits at most 100,000 retained marker memberships and
4 MiB of marker-key bytes across a window before building the marker index.
Excess is a typed refusal, never truncation, so the withheld evidence cannot be
silently lost to an allocation limit.

### 4. Whether the column was read is a fact about the read

`BookWindow` declares `ColumnEvidence::Observed` or `NotRead` for the narration
exactly as ADR 0017 §2 requires for `REMOTEID`, and for the same reason: "no
voucher carried a marker" and "the read never fetched narration" are different
facts and only the first is evidence. A proposal supplying an import identity
against a window that did not read narration is `MarkerEvidenceUnavailable` —
it cannot be `Absent`, and it cannot be `Present` on a weaker basis either,
because the evidence that could contradict that basis was skipped.

This ADR generalises `RemoteIdEvidence` into `ColumnEvidence` rather than
adding a second enum of identical shape. The concept was never about
`REMOTEID`; it was always "this column was or was not read".

### 5. The marker ranks with the other identities, and disagreement is reported

`NarrationMarker` is a third basis under ADR 0017 §5, not a tiebreaker and not
a fallback. Every rule there applies to it unchanged: unique on both sides,
one book voucher satisfies at most one proposal across bases, a cancelled or
optional voucher never yields `Present`, and a `Present` reports its
differences.

All identity lookups continue to be resolved **before any of them settles**, so
a marker selecting one voucher while a `REMOTEID` or a manual number selects
another is `IdentityConflict`. Ranking them would be the move ADR 0016 refuses
when an identifier contradicts an exact name, and adding a third signal makes
that more important rather than less: there are now three ways to disagree.

A unique marker also conflicts with a supplied manual number that selects no
observed voucher. That is `IdentityConflict`, with every matching identity kept
in the candidate set. An omitted number provides no contradictory identity;
an automatic number is not an identity. Both remain distinct from a supplied,
absent manual number.

### 6. What this basis does not reach, said plainly

The marker reaches **only vouchers Bridge itself wrote**. It says nothing about
the hand-keyed voucher, which is the case that produced ADR 0017's ₹36.13
finding and the case the capability was built for. This basis adds reach where
Bridge has written before; it does not reduce the other two bases' work, and it
must not be read as making the manual-number basis redundant.

### 7. The evidence, and its scope

§9.8's batch-identity and native-selector observations record the marker
surviving a round trip on a **Silver 7.1 Journal**. That is one product mode
and one voucher type. The marker's survival on other voucher types is
unqualified, and this ADR does not claim it.

What makes shipping that honest is the **direction of the unqualified
failure**. If a marker does not survive, the voucher reads as marker-absent and
the proposal falls through to the other bases — at worst producing a duplicate,
which is visible in the book and correctable. It cannot produce a false
`Present`, because a marker that was not written cannot match one that was.
The unqualified case fails toward the noisy direction, which is the posture ADR
0017 §7 sets out.

**Known limit.** An operator who edits a narration removes the marker, costing
a `Present` and yielding a duplicate. Same direction, same reasoning: visible
and correctable rather than silent.

## Consequences

- Presence answers "did Bridge write this?" for every voucher Bridge wrote
  under the batch-derived scheme, with no change to a qualified read profile —
  `NARRATION` is already fetched.
- The `voucher_presence` input grows `batch_id` and `bridge_txn_id` per
  proposed voucher, both optional. A proposal that supplies neither behaves
  exactly as it does under ADR 0017.
- `RemoteIdEvidence` is renamed to `ColumnEvidence`. One type, two columns.
- Books written by the legacy scheme get a count, not an identity. If those
  turn out to be common in the field, the follow-up is a qualification of
  legacy-label matching under a batch the caller names — deliberately not
  attempted here, because it needs the caller to bound the batch and this ADR
  does not have that input.

## Alternatives rejected

**Accept a marker string from the caller.** Simpler input, and it makes the
legacy-collision hazard a validation rule someone has to remember instead of a
shape that cannot express the bad case. Rejected on §1.

**Match legacy caller labels too, for reach.** This is the one alternative that
would increase coverage on older books, and it produces exactly the silent
failure — a label matching across unrelated batches — that presence exists to
prevent. Reach is not worth a false `Present`.

**Extract the marker inside the crate.** Puts a Bridge writer convention in the
portable layer and turns a hash lookup into a per-proposal substring scan.

**Treat the first of several markers as the identity.** Cheap, matches what one
existing readback helper does, and silently resolves the middle case. The
import path's stricter helper refuses it, and this contract agrees with the
stricter one.

## Amendment — 2026-10-02: the post-span basis for native posts

A client's narration is print-ready and carries no product marker (owner
decision, 2026-09-28), so a native post no longer writes `[BRIDGE:…]`, and the
marker basis cannot reach it. A fourth basis takes its place for vouchers
Bridge posts natively: **position in the post's own AlterID span** (protocol
reference §9.15, VERIFIED on two raw gateway runs: 10 Payment, Receipt and
Contra vouchers, and 5 Journals).

- **Decisive:** the target's voucher mark recorded with the dispatch intent
  before the POST; a clean response with `CREATED = N` and `LASTVCHID`; the
  mark's step equal to `CREATED` when it was measured; exactly N rows in the
  span, row k at mark + k.
- **Refuse-only cross-checks:** the content sent, narration byte for byte;
  MasterIDs ending on `LASTVCHID`; each GUID equal to the company GUID plus
  its MasterID in hex; no GUID another batch bound.
- **Persisted:** the bound GUID and MasterID, once per batch, in the journal.
  A refusal is persisted and permanent; a failure to read is not.
- **Not a fingerprint promoted to identity (ADR 0017):** content decides
  nothing. Inside a span only the post's own creates could fill, the count and
  the positions do; content can only refuse.
- **Rank:** a bound GUID ranks first, and a tag on the same voucher is not
  consulted. A bound GUID the window lacks is `bound_not_in_window`, which is
  never absence. A post that sent no tag is never attributed by one: a row
  carrying its batch's tag is a hand import of the batch's file, matched by
  content only, so it can never read as that post's voucher.
- **Deferred bind** (owner decision, 2026-10-02): when the mark after the POST
  was not read, or for a later `verify_import`, the span is `(mark, mark +
  N]`, which the clean response implies. It never binds a lost response, never
  overrides a refusal that was journaled, and requires the company's mark to
  read at least mark + N. A step measured during the post is not kept unless
  its verdict was journaled; without it, the position, content and MasterID
  checks still refuse a voucher written by anyone else. Below that the book was rolled back:
  `book_rolled_back`, nothing bound, nothing read as absent.
- **Never absence:** a voucher of an untagged native post that was not bound,
  and that its content no longer finds, is `sent_not_attributed`, never
  `not_found`. The one exception is `tally_reported_not_created`
  (bridge#1108), in the post's own readback only: a post whose own answer
  reported every counter, `CREATED 0`, one exception per voucher sent and
  nothing else, and none of whose vouchers its content finds; a batch also
  needs the voucher mark measured unmoved across the post. It reads
  Tally's answer together with that absence and, like
  `sent_not_attributed`, sits outside the absence qualification gate. A
  later verification never gives that status: a voucher it cannot find
  stays `sent_not_attributed`, and when the post's saved answer had that
  counter shape its next step says what Tally reported when the voucher
  was sent. For a batch it also needs the post's own recorded verdict
  that its voucher step matched what Tally reported creating; the mark is
  not read again for this, since it may have moved for other reasons. A
  post that landed in part (every counter reported, at least one created and
  one exception, nothing else, a total equal to the vouchers sent, the mark
  moved by what Tally reported creating) is not read as not created, since
  a count does not say which voucher, except for the one refused voucher that
  the post's own readback can name when every guard of bridge#1108 holds
  (see `docs/agent/README.md`). Otherwise the next step of a voucher the check
  cannot find adds only how many vouchers Tally reported as not created and
  that which is not known. A refusal is final, so an edit made in Tally to one voucher
  before a deferred bind refuses the binding of the whole batch.
- **Known limits:** identical twins are bound by position alone, since they
  are identical in content and their own order cannot be observed (the request
  order of vouchers that can be told apart was measured in two raw runs);
  the local journal is the trust root; writes from another Gold process are
  unmeasured; whether a data rewrite reuses AlterIDs or MasterIDs is
  unmeasured. **Amended 2026-10-13:** a restore does. After a backup was
  restored on one synthetic book, the next voucher, keyed by hand in one run
  and sent by import in another, read the number, MasterID, AlterID and GUID
  of the voucher the restore had removed (protocol reference §9.15, PARTIAL).
  So a bound GUID can name another voucher once a restored book is keyed
  past the post's mark; the rolled-back check sees a restore only while the
  mark reads below that floor.

## Amendment — 2026-11-03: a person's release of a rolled-back post's rows

A native post a rollback record covers reads `book_rolled_back` for good
(bridge#1050), and its rows stay held, so a rebuild of them is refused
(bridge#876). Its vouchers may be gone, and nothing in this contract can tell:
a voucher keyed again by hand with any difference matches no fingerprint. So
the post-span basis never frees the rows; a person may (bridge#1038).

- **The release.** `acknowledge_post_review` with `doubt` set to
  `rolled_back`, after the person has checked in Tally that none of the
  batch's vouchers is in the book, including any keyed again with other
  figures. It is recorded only after its own native dialog, which the model
  cannot answer and which lists every voucher of the batch, and only while a
  recorded rollback covers the batch, as a fresh readback reports
  (`book_rolled_back`). The dialog shows the voucher mark the cover's
  verification read, not the mark now, which a newer backup restored since
  can put at or above the post's. The `row_release` record is made by one
  constructor, from the batch's line and the `RollbackCover` the cover's scan
  returns, whose fields are private. Its `release_cover` names the cover it
  rests on (`mark_read`, `seen_by`) and the batch's company and endpoint, and
  it is written under the exclusive admission lock only if the batch's records
  are unchanged since the dialog's read and that cover still stands for that
  company and endpoint (`row_release_after`). A release is never undone.
- **What it changes, and only that.** The lookup of rows already posted
  (`vouchers_already_posted`) leaves the batch out, so the rows can go through
  an ordinary fresh build and post, with the book check and the approval
  dialog every batch meets, and fresh REMOTEIDs. The GUIDs a bind refuses to
  claim again (`guids_bound_elsewhere`) leave out those only a released batch
  bound: after a restore the next voucher created took a removed voucher's
  GUID (one lab run on 7.1), so the fresh post must be able to bind it. The
  batch keeps its records and still reads `book_rolled_back`; no verdict,
  status or binding of it changes. The skips' own scan
  (`rows_held_as_vouchers`) is not changed: a statement that skips a released
  row is still refused, which fails closed.
- **The type limit is an allow-list.** Only a batch of Journal, Payment and
  Receipt vouchers is released (`ack_release_type_not_admitted` otherwise). A
  Sales invoice is also held by the invoice readers and a Contra by the
  transfer view, which a release does not reach; a voucher type added later is
  refused until it is named, so it fails closed.
- **The person is the only guard** against a voucher keyed again with any
  difference: the fresh post's book check matches by content. So a batch
  whose vouchers the dialog cannot all list (more than ten, or one it cannot
  show within its limits) is never released (`ack_release_vouchers_not_listed`),
  and its rows are entered by hand. A
  later restore of a newer backup that holds the original vouchers, after the
  fresh post, leaves both in the book; nothing here detects it.
- **A downgrade.** A release older than this record refuses the whole import
  journal holding one, not only the released rows: every import and
  verification on that computer stops there, Journal, Payment, Receipt and
  Contra included (`scan_records`, `StatusKind`). That fails closed, as the
  stop release, the content review and the settlement already do (ADR 0004,
  the 3 November 2026 entry). `mcp-v0.7.0` (`fcfb5ff6`) knows eight status
  kinds and not `row_release`, so the oldest release that reads such a journal
  is the one that ships this change, planned as `mcp-v0.8.0`.
  - **The recovery** is to install that release, or a later one, again. The
    journal is never edited by hand.
  - **The release notes** say: once a person has released a restored batch's
    rows, do not install a release older than the one named; it can refuse
    this computer's import journal, and then every import and verification
    stops there; to recover, install that release or a later one again; do
    not edit the journal by hand.
  - **What holds it.** `a_release_flow_adds_only_row_release_to_what_mcp_v0_7_0_reads`
    (`src-tauri/src/agent_import_post_e2e_tests.rs`) runs the flow, post,
    restore seen, release and a fresh post of the released row, and checks
    that every record kind it writes is one of the eight that tag's
    `StatusKind` holds except `row_release`, that every batch line holds no
    field path or enum value beyond those that tag wrote for the Sales replay,
    with a Journal's voucher type, and that every other status record holds no
    field beyond those of that tag's `StatusRecord`.
- **Evidence owed (P1).** One lab row on a synthetic book on TallyPrime 7.1
  Silver, after the build exists: post a small batch, restore a backup taken
  before it, verify, release, then build and post the same rows (expected
  `posted_verified`), with a control in which one row is keyed again by hand
  with the same figures (expected `import_preexisting_identity`, nothing sent).
  Until that row exists the release is unverified against a real Tally.
