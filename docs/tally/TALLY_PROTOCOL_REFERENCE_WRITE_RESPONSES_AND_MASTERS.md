# Tally XML gateway protocol reference — write responses and master identity

> This is a section of the canonical [Tally XML gateway protocol reference](./TALLY_PROTOCOL_REFERENCE.md). Read its confidence-marker convention and legacy-link note before relying on a finding.

---

## 9. Writes (import)

**VERIFIED.** Writes succeed on **Education mode** — the restriction is on the *voucher date*
(1st, 2nd, 31st), not on the calendar day of entry.

### 9.1 Response shape

A bare `<RESPONSE>` root with **no `ENVELOPE`, no `HEADER`, no `STATUS`**:

```xml
<RESPONSE>
 <CREATED>1</CREATED><ALTERED>0</ALTERED><DELETED>0</DELETED>
 <LASTVCHID>295</LASTVCHID><LASTMID>0</LASTMID><COMBINED>0</COMBINED>
 <IGNORED>0</IGNORED><ERRORS>0</ERRORS><CANCELLED>0</CANCELLED><EXCEPTIONS>0</EXCEPTIONS>
</RESPONSE>
```

That is the answer to Bridge's `Import Data` envelope, and a `STATUS=1` rule cannot apply to it —
there is no `STATUS` to check. Tally's documented `Import` envelope was answered in a different
shape: an `ENVELOPE` whose `HEADER` carried `VERSION 1` and `STATUS 1`, then the same ten counter
elements, in the same order, in `BODY/DATA/IMPORTRESULT` (PARTIAL, one run, §9.4g; not counted in
§9.1a's numbering).

### 9.1a A malformed request returns a counter-less response — **fourth response shape**

**VERIFIED.** A request whose XML is not well-formed returns:

```xml
<RESPONSE>Unknown Request, cannot be processed</RESPONSE>
```

No counters. No `STATUS`. No `LINEERROR`. A parser that reaches for `CREATED` or `ERRORS`
will find nothing — and code that defaults missing counters to zero would read this as
"nothing created, no errors", i.e. a benign no-op, when in fact the request never executed.

**Treat a counter-less import response as a hard failure**, distinct from both success and
from a counted rejection.

### 9.1b XML escaping is mandatory — a default Tally group breaks naive builders

**VERIFIED.** The above failure was caused by `<PARENT>Duties & Taxes</PARENT>`. An
unescaped `&` makes the document malformed and Tally rejects the whole request.

**`Duties & Taxes` is a stock Tally group present in every company**, so this is not an edge
case — any request builder that does not escape `&`, `<` and `>` in names, narrations, party
names or group names will fail on ordinary Indian book data. Ledger names containing `&`
("Ram & Sons", "Bharat Iron & Steel") are extremely common.

Escape on the way out; the failure is total and gives no hint of which field caused it.

### 9.2 `ERRORS=0` does not mean success — **TRAP**

**VERIFIED.** A rejected voucher returned `CREATED=0, ERRORS=0, EXCEPTIONS=1` plus a
`LINEERROR`. Any success test of the form `ERRORS == 0` reports a rejected write as posted.

> **Success requires all four: the intended counter incremented, `ERRORS=0`,
> `EXCEPTIONS=0`, and no `LINEERROR`.**

An `EXCEPTIONS=1` can also come with **no** `LINEERROR` at all: under Manual numbering with
duplicates prevented, a missing or reused voucher number was refused that way on licensed 7.1
Silver (PARTIAL — observed once; §9.14). A rule that looks for a line error to explain a refusal
misses it.

**Bridge admission rule (2026-09-07).** Clean-result classification additionally
requires source presence for all seven counters: `CREATED`, `ALTERED`, `DELETED`,
`IGNORED`, `ERRORS`, `CANCELLED`, and `EXCEPTIONS`. An omitted counter is not an
observed zero. Saved responses retain these presence bits alongside their counts.
Older records without presence bits remain readable but cannot establish a clean
response, even when readback matches. Preserve the original batch for investigation;
do not infer missing evidence or resend it to obtain a cleaner receipt.

`LINEERROR` text is **untrustworthy for cause attribution** — an out-of-range date produced
"Voucher date is missing" when the date was present.

**A batch can be created in part — PARTIAL, one run** (licensed TallyPrime 7.1 Silver, a
synthetic company, 2026-10-02). One gateway import of three Payment vouchers, in Bridge's
`Import Data` envelope, of which the second debited a ledger the book did not hold:
- Tally answered `CREATED 2, ERRORS 0, EXCEPTIONS 1`, every other counter 0, and one `LINEERROR`
  naming the ledger. `LASTVCHID` was the last created voucher's MasterID; `LASTMID` was 0.
- Read back within a minute, the other two vouchers had been created, in request order. The
  company's voucher mark (`ALTVCHID`) stepped by 2. The rejected voucher took no MasterID and no
  AlterID. This read-back is not committed.

In this run `EXCEPTIONS` equalled the number of rejected vouchers (one), and nothing in the answer
named which voucher it was: the `LINEERROR` names a ledger, not a voucher. The answer alone is
preserved byte for byte as a test fixture (bridge#1107). §11c.5 records the same
`CREATED`/`EXCEPTIONS` split for a batch of 50 (`CREATED 49, EXCEPTIONS 1`).

**More than one rejected voucher — PARTIAL, one run each** (the same company and envelope,
2026-10-03). No missing ledger was named by two vouchers.
- Three vouchers, each naming a missing ledger: `CREATED 0, EXCEPTIONS 3`.
- Bad, good, bad: `CREATED 1, EXCEPTIONS 2`; the middle voucher was created.
- Two rejected vouchers carrying three missing ledgers between them: `CREATED 0, EXCEPTIONS 2`.
- Each answer carried one `LINEERROR`, naming only the last rejected voucher's ledger. Where
  nothing was created, neither the voucher mark nor the master mark moved.

So in these runs `EXCEPTIONS` counted rejected vouchers, not missing ledgers, and the `LINEERROR`
never identified every rejected voucher. The first and third answers are preserved byte for byte as
test fixtures (`batch-import-all-missing-ledgers`,
`batch-import-two-missing-ledgers-in-one-voucher`). Not measured here: other editions, and Education
mode. A second cause of rejection is measured below.

**Another cause of rejection — PARTIAL, one run** (2026-11-05, TallyPrime 7.2, licensed, one synthetic
company with inventory integrated). A Journal with one line on a ledger under Stock-in-Hand, which
ComplyEaze Bridge's own checks admit, was sent once: `CREATED 0, EXCEPTIONS 1`, every other counter 0,
and a `LINEERROR` reading "Cannot use '<ledger>': Ledger under Stock-in-Hand!" placed ahead of the
counters. The lab read, in the same sitting and without committing the answers, that the voucher mark did
not move, that no voucher was added and that no dialog showed. A Journal with a
line on the Cash ledger, sent the same way, was stored (`CREATED 1`). So `EXCEPTIONS` again counted
the rejected voucher, here for a cause other than a missing ledger, and the `LINEERROR` again named
a ledger, not a voucher. The answer is preserved byte for byte as a test fixture
(`single-import-stock-in-hand-journal`). Not measured in that run: a book not integrated with
inventory; a Bank ledger on a Journal; Payment, Receipt or Contra; TallyPrime 7.1. The same line
through `post_import`, alone, in a batch and between twins, is measured next.

**The same cause through `post_import` — PARTIAL, one run each** (TallyPrime 7.2, single-user
edition, a synthetic company with accounts integrated with inventory, a master build reporting
0.7.0, 2026-11-11; bridge#1108).

The refused voucher was a Journal debiting a ledger under Stock-in-Hand, and Bridge's own checks
before approval passed it. Tally refused it in the answer, with one `LINEERROR` naming the ledger.

The counters below are from the import answers of these 2026-11-11 posts, which are committed.
Every statement about these posts' marks, the created vouchers' IDs or the rows found is something
the lab read, without committing the reads.

- **Alone:** `CREATED 0, EXCEPTIONS 1`, `LASTVCHID` 0. The lab read, without committing the reads,
  that neither mark moved.
- **Second of three Journals:** `CREATED 2, EXCEPTIONS 1`, every other counter 0, `LASTVCHID` 3.
  The lab read, without committing the reads, that:
  - the voucher mark stepped by 2 and the master mark did not move;
  - the two created vouchers took AlterID and MasterID 2 and 3, in request order;
  - no row was found for the refused one.
- **Between two identical Journals:** `CREATED 2, EXCEPTIONS 1`, `LASTVCHID` 5. The lab read,
  without committing the reads, that both identical vouchers had a row.
- **In all three:** all seven counters present, and `COMBINED` and `LASTMID` 0.

So `EXCEPTIONS` counted the refused voucher for this cause too. Each request, as Bridge rendered it,
and each answer is preserved byte for byte as a test fixture (`import_post_partial_landing_*`).
Bridge's own span, mark and verification reads of these 2026-11-11 posts were not kept as bytes and
are not committed.

**Refused voucher first, and last, of three Journals: PARTIAL, one run each.** The second-of-three
post was run again, and then with the refused voucher first and with it last, on 2026-11-12
(TallyPrime 7.2, single-user edition, a synthetic book with accounts integrated with inventory; rows
R0, R1 and R2 of #1108).

- In all three the import answer is byte-identical to the second-of-three answer above:
  `CREATED 2, EXCEPTIONS 1`, `LASTVCHID` 3.
- The voucher mark stepped from 1 to 3 and the master mark stayed at 213.
- The verification read after each post held exactly the two other vouchers, with AlterID and
  MasterID 2 and 3, and no row for the refused one, whichever position it had.

For these three posts the requests and Bridge's own mark and verification reads are committed, under
`tests/fixtures/agent/partial-landing-rows/` of the protocol crate; its `PROVENANCE.md` says what was
changed in the bytes.

Not measured: two refusals, a refusal of one of two identical vouchers, another release, and a
multi-user edition.

### 9.3 Voucher idempotency depends on `REMOTEID` — **this section's title used to say the opposite**

**VERIFIED, on an automatically numbered voucher type.** Re-sending an identical voucher payload
carrying the same `VOUCHERNUMBER` created a **second voucher**.

Read that precisely, because the obvious paraphrase — "Tally does not dedupe on the voucher
number" — is false in two directions. Under **automatic** numbering the supplied number is
*discarded* (§9.8), so the two sends never shared a stored voucher number and nothing could have
deduped on it. Under **Manual + `PREVENTDUPLICATES=Yes`**, §9.8 records that a repeated number is
**cleanly rejected** — a qualified rejection that a reader of this sentence would otherwise never
look for. Qualified narrowly, though: §9.8 measured a **failed `Alter`**, and its own rule forbids
carrying that observation to a different request identity mechanism. A crash retry sends a
`Create`, which is **UNVERIFIED** here, as is the behaviour on any licensed SKU — §9.8's scope
clarification covers a licensed Journal `REMOTEID` repeat and says in terms that it establishes
neither voucher-number identity nor the configured numbering method. Do not read this sentence as
promising a crash-retry is safe under Manual numbering.

So: on the numbering method measured here, a crash-retry duplicates client data unless the
integrator prevents it.

**That measurement stands; the conclusion drawn from it did not.** This section was headed *"No
natural idempotency for vouchers"*, and it was read — including by me, repeatedly — as saying no
idempotency mechanism exists.

Note what that means about the failure. This document was never *wrong*: **§9.8's scope
clarification has carried the upsert result since 2026-09-06**, with the counters and the file
SHA, and links `IMPLEMENTATION_GUIDE.md` §3.3a. The defect was navigational — the narrow case
stated under a heading that reads as the general one, five sections earlier, with no pointer to the
exception. A reader who lands here stops here. That is the whole reason a cross-reference is worth
as much as a measurement.

§3.3a supersedes the general reading:

```
import #1  REMOTEID="…-001"  ->  CREATED=1  ALTERED=0
import #2  byte-identical    ->  CREATED=0  ALTERED=1
vouchers in Tally afterwards ->  1
```

**With a client-supplied `REMOTEID`, a re-import upserts. It does not duplicate.** The vouchers
measured here carried **no** client `REMOTEID`, so Tally assigned its own and every send was a new
object — that was the uncontrolled variable, and the title generalised past it.

Consequences, since a stale reading of this section is expensive in both directions: an integrator
who believes there is no idempotency builds a dedup table or a narration hack it does not need, and
one who supplies a `REMOTEID` without knowing it upserts can silently **overwrite** an earlier
voucher by reusing a key.

**Not the outbox, though.** `REMOTEID` prevents a duplicate; it does not tell you, after a crash,
*what you sent*. The `REMOTEID` **attribute** does not echo the client key on readback (below), so
the exact key and payload must remain on disk for read-only reconciliation. They do not
authorize a resend after an unknown outcome; restart behaviour remains unqualified. See
`IMPLEMENTATION_GUIDE.md` §§3.3–3.5 and the playbook's held recovery flow. Be precise about the
field: the key itself does survive anywhere Tally does not own — a narration marker comes back —
and a categorical "Tally does not return the key" would send recovery work to discard the one
attribution channel that works. The durable dispatch intent stays — see the
`row fsynced before dispatch` invariant in `IMPROVEMENT_PLAN_2026H2.md` and the
restart-reconciliation flow in `docs/agent/README.md`.

§3.3a has the full table, including that `ACTION="Alter"` with a `REMOTEID` creates a duplicate —
inverted from intuition. **That is a reason not to use `Alter`, not a reason to use `Create` as a
correction path:** every correction sends a *different* payload, and changed-payload behaviour is
UNVERIFIED (below). This section prescribes no correction path.

**The `REMOTEID` *attribute* does not echo the client key on the one path where this was checked.**
§3.3a records that Tally overwrites the attribute with its own value; what came back was a
*company-GUID + master-id* pair. The committed capture
`src-tauri/crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml`
shows a voucher Bridge imported returning
`REMOTEID="<TALLY-COMPANY-GUID>-<MASTER-ID>"` where the client key was
`<CLIENT-BATCH-KEY>`. These are redacted illustrative placeholders that preserve the observed field relationship.

**Be precise about which field.** The client key is *not* absent from that response — the same
capture returns
`<NARRATION>… [BRIDGE:<CLIENT-BATCH-KEY>]</NARRATION>`, and §9.8 records that the
`REMOTEID` and the narration marker were the same batch-derived UUID. So the observation is
field-specific: **the attribute is overwritten; a marker you place in a field Tally does not own
survives.** Stating it as "the client key appears nowhere" would contradict a byte-level check of
the very capture cited.

On that path, then, the client value is **stored and matched for upsert** while not being readable
back *through that attribute*, and a readback comparing the returned `REMOTEID` against the one you
sent rejects a legitimate import.

Whether the client key also works as a **`Delete`** selector is a separate question and is
**UNVERIFIED here**: §9.7's Delete row was measured on this document's Edit Log 7.0 Educational
baseline (§0), not on a licensed instance, and not by client key on these voucher types. Do not
read "usable as a key" into it.

**Scope: one Silver 7.1 Journal readback. PARTIAL.** Whether another voucher type, request shape or
Tally version preserves the client value is **UNVERIFIED** beyond what the 2026-10-09 paragraph below
records: on Windows Silver 7.1 a person-imported Receipt and Payment also read back the voucher's own
GUID. Do not generalise this into a rule that
the attribute is never useful — on a release that did preserve it, that rule would discard real
identity evidence. Check what your own readback returns before relying on it either way.

**Added 2026-10-09: a file Bridge built and a person imported, on Windows (issue #1413, steps 9 and 11). PARTIAL.**
TallyPrime Release 7.1 Silver on Windows 10 (22H2, build 19045), a synthetic company, six vouchers (two
Receipts and four Payments) from a file Bridge built, imported by a person through Tally's Import screen,
not over the gateway. The vouchers were read back over the gateway by narration.

- **VERIFIED, six of six: the `REMOTEID` attribute in the export is the voucher's own GUID
  (`<TALLY-COMPANY-GUID>-<MASTER-ID>`), not the id in the file.** The response has no separate `REMOTEID`
  element. The file's id survives only in the `[BRIDGE:<FILE-VOUCHER-ID>]` narration tag (on the two
  vouchers whose narration Tally's screen showed, the tag equals that voucher's `REMOTEID` in the file;
  on all six, the narration, tag included, was compared with the file and matched). This is the field
  relationship of the capture above, now also seen for Receipt and Payment vouchers imported through
  Tally's Import screen.
- **VERIFIED by readback: an unchanged re-import of the same file (its SHA-256 checked just before) still
  upserted.** Six AlterIDs advanced (2 to 7 became 8 to 13), the voucher mark moved by six, no GUID,
  MasterID or voucher number was new, the company still held six vouchers, and date, type, every entry
  and the narration matched the file again.
- **PARTIAL: no counters.** On the re-import, Tally's screen showed only "Import successful", with no
  created, altered, ignored or error counts (the first import's screen was not captured), so this is a count-and-readback result without the captured response that the
  qualification paragraph below asks for before a voucher type is recorded as qualified. It does not qualify Payment or
  Receipt on that standard.
- **NOT established:** which field Tally matched on (the `REMOTEID` the file sent, or something that
  coincides with it in this file: nothing was varied), and a re-import with changed content on this
  path. Tally's own counters for either import were not measured.

**Do not replace attribution with a content fingerprint.** The obvious substitute — confirm the
voucher by date, ledger entries and amount — is not an attribution key: a company holding a
recurring or duplicate same-day payment already contains a voucher with that tuple, so a
pre-existing voucher can stand in for a write that never happened. Bridge's own verifier treats a
fingerprint-only match as `matching_content_observed` and reaches `posted_verified` only through a
narration-tagged match, with pre-import boundary and identity checks around it
(`src-tauri/src/agent_import.rs`).

**Carry a marker in a field Tally does not rewrite** — which is what the capture above shows
working, and why Bridge's verifier is built on the narration tag rather than on the attribute.

**§9.8's scope limit still applies to all of the above.** The exact-file repeat was measured on the
licensed **Journal** path; §9.8 says explicitly that it does not establish other request shapes,
other voucher types, or universal `REMOTEID` semantics. Treat upsert-on-repeat as verified for
Journal and **UNVERIFIED elsewhere** (for Payment and Receipt see the 2026-10-09 paragraph above: PARTIAL, readback
only, no counters, not a qualification; Receipt counters from one gateway run are in §9.3a).

**Qualifying another voucher type takes a captured response, not a count.** A repeat that was
rejected, or whose transport failed before Tally processed it, also leaves the voucher count at
one — so "re-import and check the count" can promote semantics that were never exercised. Match
what §9.8 required of the Journal evidence: a captured response showing `CREATED=0, ALTERED=1`
with every failure counter zero, plus a readback proving it is the **same object** (unchanged GUID
and master ID), and only then record the type as qualified.

> **Scoped correction, 2026-09-16 — changed payloads were measured over the gateway, and they
> replace.** The paragraph below was right that nothing had measured them; it no longer describes
> the licensed gateway path. On **licensed TallyPrime 7.1 Silver**, over the XML gateway, into a
> synthetic company, using hand-built XML that copies the envelope and voucher element shape
> `render_import_xml` produces. None of it was sent through Bridge's own binary:
>
> | Voucher | Sent again under the same `REMOTEID` | Response | Readback |
> |---|---|---|---|
> | Journal, 3 entries | amounts changed | `CREATED=0 ALTERED=1` | new amounts |
> | Journal | one entry removed | `CREATED=0 ALTERED=1` | **2 entries; the removed one gone** |
> | Journal | an entry added back | `CREATED=0 ALTERED=1` | 3 entries |
> | Payment, 3 entries | amounts changed, then one entry removed | `CREATED=0 ALTERED=1` each | as sent |
> | Payment | date moved a day | `CREATED=0 ALTERED=1` | new date |
> | Payment, bare lowercase UUID `REMOTEID` | amount and date changed | `CREATED=0 ALTERED=1` | as sent, GUID unchanged |
> | Receipt | amount changed, then counterparty ledger changed | `CREATED=0 ALTERED=1` each | as sent |
> | Contra | amount changed | `CREATED=0 ALTERED=1` | as sent |
> | Payment | re-sent as a **Receipt** | `CREATED=0 ALTERED=1` | **now a Receipt** |
> | Receipt, 2 entries | a party entry added, then removed again | `CREATED=0 ALTERED=1` each | 3 entries, then **2; the removed one gone** |
> | Contra, 2 entries | an entry added, then one removed | `CREATED=0 ALTERED=1` each | 3 entries, then **2; the removed one gone** |
> | Payment, 2 entries | an expense entry added | `CREATED=0 ALTERED=1` | 3 entries, date kept |
>
> The Journal amount and entry-removal rows and the three-entry Payment row are bridge#429; the rest
> are follow-ups the same day, in which every other counter was zero, including `EXCEPTIONS`. The
> last three rows came from a second follow-up, which re-ran the unknown-ledger canary first; it still
> failed closed. **Contra's added entry was a second entry on a ledger the voucher already carried**,
> because the synthetic company holds only two bank ledgers absent from the client book loaded beside it. Adding
> an entry on a *different* ledger is observed for Journal, Receipt and Payment only. Date
> and voucher-type replacement were each observed on a Payment only. Exactly one voucher carried each marker
> afterwards and `ALTERID` advanced on every alteration. **Same object:** each voucher kept the GUID
> it was created with, and creations interleaved with the alterations took the next GUIDs, so no
> alteration allocated a new object.
>
> So the entry set is **replaced, not merged**, and so are date and even voucher type — which is
> itself a hazard: an upsert will silently turn a Payment into a Receipt. Bridge's amendment path
> (`src-tauri/src/agent_import_amend.rs`) relies on the replacement and refuses type changes.
>
> **Still not measured:** a changed payload imported through Tally's own Import menu rather than the
> gateway, and Tally's counters for any Import-menu import (only an unchanged re-import of a Bridge-built
> file on Windows Silver 7.1 is recorded above, PARTIAL: no counters);
> Education or any other release (Gold is measured for a same-`REMOTEID` upsert of Payment, Receipt and
> Contra in §9.14); bill allocations, inventory or tax entries; a voucher that
> is cancelled or optional; and an alteration made in Tally's UI between the two imports. The
> `REMOTEID` attribute on readback returned Tally's own `<company GUID>-<id>`, as recorded above,
> so the voucher is still located by its narration marker.

**Changed payloads are a separate, untested case.** Everything above is a *byte-identical* repeat.
`IMPLEMENTATION_GUIDE.md` §3.3a's own untested list includes "when the payload differs from the
original (partial update semantics)". So a corrected voucher re-sent under the same `REMOTEID` may
overwrite, may partially update, or may duplicate: **UNVERIFIED**. Do not prescribe re-import as a
correction path on that basis. Delete by `REMOTEID` and create afresh is the path with the
better evidence, but read §9.7's boundary before treating it as settled: the Delete row in that
matrix belongs to this document's **Edit Log 7.0 Educational** baseline (§0), which qualifies
nothing for licensed standard TallyPrime.

**But §9.12b does.** A one-sided invoice voucher was removed on a **licensed TallyPrime 7.1 Gold**
book with `ACTION="Delete"` keyed by the **client-supplied** `REMOTEID`, and a corrected voucher
created in its place. So the delete is confirmed on Gold for that voucher shape, and reading only
§9.7 here would give a Gold implementer the opposite of what this document already establishes
five sections later.

Scope it precisely rather than in either direction, and mind what §9.12b actually is:
**§9.12 is marked PARTIAL — a hand import through the desktop UI, which produces no gateway
response at all.** So §9.12b establishes a **stored-state** effect on licensed Gold for an invoice
voucher: the voucher was gone afterwards. It does not establish the gateway path, and by this
section's own requirement below it cannot — there is no delete response to show `DELETED=1` with
clean counters.

So the two measurements cover different halves and neither covers the third case:

- **Gateway, Edit Log 7.0 Educational — VERIFIED.** §9.7's Voucher/Delete cell is `DELETED=1`
  keyed by `REMOTEID`, read back and confirmed. That *is* the gateway path, and it is the working
  correction primitive for anyone targeting that environment.
- **Stored state, licensed 7.1 Gold — confirmed via the UI (§9.12b).** The voucher was gone
  afterwards. No gateway response exists to corroborate it.
- **Gateway on a licensed SKU — UNVERIFIED when this was written (2026-09-25); now PARTIAL, once per
  profile.** §9.7 does not reach it because its baseline is Educational, and §9.12b's first
  measurement does not reach it because a UI import returns nothing. Two single observations exist:
  - licensed Silver, Journal, `DELETED=1` on a `REMOTEID` delete (§9.14, PARTIAL: observed once);
  - licensed Gold, a gateway `Delete` by the creation `REMOTEID` returned `DELETED=1` for one
    directly imported voucher (§9.12b, 2026-09-28, PARTIAL: one voucher).

  §9.14's Gold block records a same-`REMOTEID` upsert, not a delete.

Say which of the three you are standing on. "Delete works" is established in two of them and, in
the one a licensed integration actually runs in, has one PARTIAL observation per profile.

**Qualifying it on a new SKU or voucher type takes more than "read one voucher back".** A single
read cannot tell *the original is gone* from *my read did not cover it*: an incomplete, failed or
mis-scoped read looks exactly like a successful delete, and finding the **replacement** proves
nothing about the original. If the delete silently failed and the create succeeded, both vouchers
are in the book and a naive check qualifies the path for the next batch. What it takes:

- the delete's **own response**, showing `DELETED=1` with every failure counter zero — not the
  create's;
- a **company-pinned** read of the same date range before and after, complete enough that an empty
  result is distinguishable from an unfiltered one (read a range you know holds other vouchers, and
  confirm those still come back);
- the voucher count moving by exactly the expected amount across the pair;
- **the original's own identity absent from the after-read** — capture its `GUID` and `MASTERID`
  *before* sending the delete, and confirm those exact values are gone, not merely that one fewer
  voucher came back.

That last bullet is the one the others cannot cover, and it is the failure this procedure exists to
detect. **The thing being qualified is the selector.** If `REMOTEID` selected the wrong voucher,
the response still says `DELETED=1`, the count still falls by one, the read is still complete — and
the original is still in the book while the procedure records the selector as working. Every
count-based check is satisfied by *a* deletion; only an identity check is satisfied by *the right*
one.

The same reasoning rules out identifying the original by its date, amount or ledger set: a
destructive selector that hit a similar voucher passes that comparison too. Use the identity Tally
assigned.

**A resend after a person's change undoes that change** — **PARTIAL 2026-09-25; licensed TallyPrime
7.1 Silver, one synthetic book, gateway, one run of each, captures not committed.** Three Journals
were created with client `REMOTEID`s, then each was changed and resent with `ACTION="Create"`, the
same `REMOTEID` and a changed amount:

| Change before the resend | The change's own response | The resend's response and effect |
| --- | --- | --- |
| `ACTION="Cancel"` | `ALTERED=1`, `CANCELLED=0`; the voucher shows `ISCANCELLED` Yes, entries removed | `ALTERED=1`; the voucher is **un-cancelled** with its entries restored |
| upsert with `ISOPTIONAL` Yes | `ALTERED=1`; optional, and the voucher number moved | `ALTERED=1`; still optional (the omitted flag is kept), renumbered again |
| `ACTION="Delete"` by the `REMOTEID` | `DELETED=1` | `CREATED=1`; the voucher is **re-created** under a new GUID |

So a resend with a changed payload reverses a person's cancel or delete, and a delete leaves no
voucher to show that the `REMOTEID` was ever used: a book check cannot stand in for a record of
what was sent. A byte-identical resend after a cancel or delete was **not measured**, so it may not
be assumed safe either. Note also that a cancel reports `ALTERED`, not `CANCELLED`.

### 9.3a After a refusal, a corrected send under the same `REMOTEID` answered `ALTERED=1` while creating

**PARTIAL: one synthetic company, run by hand over the XML gateway, one run of each step, on the lab's
TallyPrime 7.1 Silver (the earlier rounds on that lab record the licence and release; these answers do
not show them). The files were rendered by Bridge's code: Receipt, Accounting Voucher View,
`ACTION="Create"`, no `VOUCHERNUMBER` sent, so Tally numbered every voucher. Seen again on a second
book [partial].**
Every answer below is a complete response read by structure; each window and mark read is a complete
envelope. The ids are the `REMOTEID`s the files carried.

| Step | Sent | Response | Afterwards |
|---|---|---|---|
| 1 | Receipt 100.00, id A | `CREATED=1 ALTERED=0`, `LASTVCHID=12` | one voucher, Receipt 1, `ALTERID` 18 |
| 2 | the **same file** again, id A | `CREATED=0 ALTERED=1`, `LASTVCHID=12` | still one voucher: same GUID, `MASTERID` and number; `ALTERID` 19 |
| 3 | the same content, id B | `CREATED=1`, `LASTVCHID=13` | a second voucher, Receipt 2, `MASTERID` 13 |
| 4 | Receipt 200.00 naming a ledger the book lacks, id C | `CREATED=0 ERRORS=0 EXCEPTIONS=1`, `LASTVCHID=0`, one `LINEERROR` (the ledger does not exist) | the counters show nothing created; the voucher mark did not move (20 to 20); the next window read, after step 5, shows no extra voucher and no number gap |
| 5 | the corrected 200.00 Receipt, **id C again** | `CREATED=0 ALTERED=1 ERRORS=0 EXCEPTIONS=0`, `LASTVCHID=14` | **a new voucher**: Receipt 3, `MASTERID` 14, vouchers 2 to 3, mark 20 to 21 |
| 6 | control: Receipt 300.00 naming the missing ledger, id D | refused as in step 4 | the voucher mark did not move (21 to 21); the window read after step 7 shows no extra voucher and no number gap |
| 7 | the corrected 300.00 Receipt, **a new id E** | `CREATED=1`, `LASTVCHID=15` | a new voucher: Receipt 4, `MASTERID` 15, `ALTERID` 22; the mark read at the end of the run is 22 |

The windows echo each voucher's own GUID as its `REMOTEID` attribute, so which id produced which
voucher comes from which file was sent, not from a readback. Steps 5 and 7 are **not** a one-variable
pair: they also differ in amount (200.00 against 300.00) and in the id of the refused file (C against
D). Only the contrast inside each pair (same id again, or a new id) is the observation.

- **VERIFIED (this book, same-id case): after a refusal, `ALTERED=1` can mean "created".** Step 5
  created a voucher that did not exist, yet Tally counted it as an alteration. The corrected send under
  a new id (step 7, a different amount) was counted `CREATED=1`. What Tally remembers about the refused
  id, and whether the amount or the order matters, is an inference, **UNVERIFIED**; one run each.
- **VERIFIED (this book): a repeat of the same file under the same id upserts for a Receipt** (step 2):
  one object, its GUID and `MASTERID` kept, `ALTERID` advanced, nothing new created. That is the response
  and same-object evidence §9.3 asks for, from one book; recording Receipt as qualified is a separate
  decision this section does not make.
- **VERIFIED (this book): the same content under a new id is a second voucher** (step 3).
- **VERIFIED (this book): a refused send moved neither the voucher mark (`ALTVCHID`, 20 to 20 and 21
  to 21) nor the master mark (`ALTMSTID`, 223 throughout), and left no gap in the numbers** (steps 4 and
  6), read from the marks and the later windows, not from a window straight after each refusal. The
  descriptive counters in the answers' `CMPINFO` block did rise across each refusal (`LEDGER` 23 to 24,
  then 28 to 29), as they rose across other reads in the run; what they count is not established, so
  nothing here rests on them.
- **Rule: the import id (`REMOTEID`), not the voucher number.** A retry after a refusal goes out under
  a **new** `REMOTEID`. Bridge's native post sends a fresh one for every post (the resend note in the
  voucher-writes part) and so never reuses one. Never read `ALTERED=1` on a first send as "the voucher was already there", and never read it as
  "nothing was created": the voucher count and the voucher mark, read back, decide. No request here
  carried a **voucher number**, so this section measured nothing about it and does not argue against
  resending a rejection that readback has confirmed absent under the same number.
- **Bridge's exact check stays as it is.** `is_clean_success_for` requires the counter it expects, so
  step 5 would read as not clean. That is a loud failure in the safe direction. Do not loosen it to
  accept `ALTERED=1` for a create.
- **VERIFIED (this book): the same behaviour on a Sales voucher, in a second shape.** A zero-value Sales
  voucher in the accounting view (id A) was refused (`EXCEPTIONS=1`, no `LINEERROR`, voucher mark
  unchanged). A normal Sales invoice in the invoice view (100.00 plus 2.50 and 2.50), sent later under the
  same id, answered `CREATED=0 ALTERED=1`, `LASTVCHID=22`, yet it did not exist before: the voucher mark
  moved 29 to 30 and the voucher was found, `ALTERID` 30, included in GSTR-1. The two files differ in view,
  amount and zero value, so this is still not a one-variable pair (see §9.18 for the zero-value refusal).
- **Not measured:** Manual numbering, so a resend under the same number is not tested here; other
  kinds of refusal than a missing ledger and a zero value; Gold and Education; a restart
  between the two sends; whether the corrected send of step 5 is the same object a later
  readback by narration marker would find.

Evidence: the answers (`workorder/aw5-receipt-*.xml`, `aw5-window-*.xml`, `aw5-marks-*.xml` and `aw-marks-end-extra.xml`) are held on
the repository's `lab/1342-capture-answers` branch at `ec1eaae16`, listed by SHA-256 in its `SHA256.txt`;
the requests (`w5-receipt-*.xml`) are on `lab/1342-capture-requests` at `5cc927e5`. Step 2 sent
`w5-receipt-first.xml` a second time; only the answers' `SHA256.txt` ties that answer to it, as there is no
separate request file.

### 9.4 Master re-create is a silent Alter

**VERIFIED.** Re-sending an identical ledger `ACTION="Create"` returned `CREATED=0,
ALTERED=1` with no error — the existing master was **overwritten** with the retry payload.
The observed counters distinguish an alteration of an existing master from creation
of a new one. This experiment did not establish protection against a concurrent
foreign writer or recovery of an unobserved prior master.

A `Create` with the same name and a different parent, bill-wise flag and opening balance replaced
all three at once, in one PARTIAL run on licensed 7.1 Silver (§9.4g). The documented `IMPORTDUPS`
option `@@DupIgnoreCombine` was counted as `ALTERED`, not `IGNORED`, in both Bridge's envelope and
Tally's documented one (PARTIAL: one run per envelope, plus a case variant in Bridge's; §9.4g).

The required implementation workflow is maintained in
[Implementation Guide §3.6](IMPLEMENTATION_GUIDE.md#36-master-re-create-is-a-silent-alter)
and `PROMPT_PLAYBOOK.md` Phase 4 step 3a. This section records the gateway observation;
it does not grant dispatch authority from a pre-read.

**A rename by `Alter` changes only the name. VERIFIED on one run (licensed TallyPrime 7.1 Gold, one
client book, 2026-09-28).**
- **Request.** `REPORTNAME` `All Masters`. A `LEDGER` (or `GROUP`) with `NAME="<old name>"` and
  `ACTION="Alter"`, carrying only
  `<LANGUAGENAME.LIST><NAME.LIST TYPE="String"><NAME><new name></NAME></NAME.LIST><LANGUAGEID>1033</LANGUAGEID></LANGUAGENAME.LIST>`.
- **Pilot ledger.** An Object export (`TYPE=Object`, `SUBTYPE=Ledger`, `FETCH *`) was taken before and
  after the rename. The textual diff held only the name, `ALTERID` and the company's ledger counter.
  Opening balance, parent, GUID and `MASTERID` were unchanged. `ledger_movement` showed the ledger's
  vouchers still attached.
- **Then about 120 more ledgers** returned `ALTERED` equal to each request's count. Two groups were each
  piloted with the same Object diff.
- **Re-read.** A compliance `ledger_masters` read of all the book's ledgers (about 700) found the count unchanged and
  every renamed ledger under its new name. Parent, opening balance and GSTIN fields had 0 changes.
- **Scope.** The GUID was diffed only for the pilot ledger and the two piloted groups, and it was
  unchanged (§12a.9 observed the same for a rename in Tally's screens). The other renamed ledgers (about 120) were
  counted and re-read for parent, opening balance and GSTIN, not for GUID. Aliases and a rename that
  collides with an existing name were not measured.
- **Confidence.** VERIFIED because the pilot was diffed before and after and about 120 more were counted;
  still one session on one client book, so **Confidence: PARTIAL** beyond it.

### 9.4a A partial ledger `Alter` preserves the omitted Party GSTIN

**VERIFIED (2026-08-28; one licensed TallyPrime Silver synthetic lab company).** A ledger was
created with `INCOMETAXNUMBER=ZZZZZ0000Z` and
`PARTYGSTIN=27ZZZZZ0000Z1Z5`. A subsequent `ACTION="Alter"` request identified that ledger
by its `NAME` attribute and carried only
`<INCOMETAXNUMBER>ZZZZZ0001Z</INCOMETAXNUMBER>`. It returned `ALTERED=1`, `ERRORS=0`,
`EXCEPTIONS=0`, and no `LINEERROR`. The readback then contained both the updated PAN and the
original Party GSTIN.

This is evidence for the observed `PARTYGSTIN` preservation behaviour only; it does **not**
establish that every omitted ledger field is preserved on every Tally version or SKU. The raw
synthetic read responses and the exact native master/balance/group responses are retained in
the repository's `master_fields_lab` fixtures; every request in the lab run was bracketed by a
200 `/status` response and every write was explicitly scoped to the lab company.

**A sent list is not merged (PARTIAL; 2026-10-08; one licensed TallyPrime 7.1 Gold book, one
stock item, once).** An `Alter` that carried a stock item's GST details list holding one new
dated entry left the item with only the entry sent: its older entry, which held the HSN, was
gone. The preservation above is of an omitted scalar field; a list that is sent stands for the
whole list. Not measured: a ledger's lists (GST rate and HSN details, the dated registration
history, the mailing details), and other releases. Until they are, a writer treats every list it
sends as replacing the stored one, and sends the whole list as read, with its addition. The run's
request and responses are not in this repository.

### 9.4b Master-name matching: case- and separator-insensitive, otherwise exact

**VERIFIED 2026-07-30** — recorded in `IMPLEMENTATION_GUIDE.md` §3.3a's sibling §3.3b since then,
and promoted here because it is observed gateway behaviour and this document is where behaviour
lives. Measured against a ledger named `BRIDGE-PROBE-LEDGER-A` and one named `ZZ Ram & Sons Pvt Ltd`:

| Supplied name | Result |
| --- | --- |
| exact | **matched** |
| lowercase | **matched** |
| trailing space | **matched** |
| `BRIDGE PROBE LEDGER A` (hyphens → spaces) | **matched** |
| `ZZ Ram AND Sons Pvt Ltd` (`AND` for `&`) | **rejected** |
| `ZZ Ram & Sons` (missing suffix word) | **rejected** |
| `ZZ Ram & Son Pvt Ltd` (singular for plural) | **rejected** |
| entirely different name | **rejected** |

Tally folds **ASCII case**, and accepted a **space supplied where the master carries a hyphen**. It
is otherwise **exact on letters**.

**That separator result is directional.** The measurement sent `BRIDGE PROBE LEDGER A` against a
master named `BRIDGE-PROBE-LEDGER-A`. The reverse — supplying `A-B` against a master named `A B` —
was never sent, and a fold treating the two as interchangeable would substitute a name Tally might
reject.

Stated that narrowly on purpose. "Normalises separators" reads as *separators generally*, and a
skimming implementer folds underscores, slashes and en dashes together — binding a voucher to the
wrong ledger. One separator was measured, in one direction. The table below marks every row.

> **RULE: wherever the question is "will Tally treat these as the same master?", ask an
> asymmetric predicate `accepts(candidate, tally_name)` — never string equality, never a looser
> fold, and never a canonical form.**

**Name the sides by where the name lives, not by which way it is travelling.** `tally_name` is the
spelling **Tally holds**; `candidate` is the other one, whatever its provenance. The substitution
below belongs on the `tally_name` side because *that is the side the measurement placed it on* —
not because that side happened to be "stored".

The distinction is load-bearing for every offline consumer. A binder holds a document name and a
catalogue name and asks which master the operator meant; it then writes the **catalogue's**
spelling, so Tally is never asked to match the document name at all. Nothing is supplied, and
nothing travels. Parameters named for the direction of travel give such a caller the right answer
for a reason that misrepresents why — and the next reader, with no travel direction to reason
from, swaps the arguments to whatever reads naturally and lands on the UNVERIFIED direction with
nothing to catch it. A rule that is accidentally correct for a class of consumer will eventually
be wrong for one of them. Named this way, the import case and the binder case are the same rule
rather than a rule and an analogy.

**Why not a canonical form.** `canon(x) == canon(y)` is symmetric by construction: it cannot hold
in one direction and not the other. The one separator result here *is* directional — a space was
supplied where the master carried a hyphen, and the reverse was never sent — so any canonical form
expressing it also asserts the direction that was not measured, and binds `A-B` to a master named
`A B` on no evidence. The table below marks that row UNVERIFIED and a canonical form quietly
overrides it.

**One measured transformation per alternative — never two at once.** The captures tested case,
one trailing space, and the hyphen separator in *separate* requests. A predicate that applies all
three and then compares once asserts their **combinations**, which were never sent: a lowercased,
space-substituted name with trailing whitespace is three untested steps deep. So each alternative
below transforms an otherwise untouched pair:

```text
accepts(candidate, tally_name):
    # `tally_name` is the spelling Tally holds. Each line is one measured
    # result. Do not compose them; do not add a line without a capture.
    return candidate == tally_name                                 # exact — VERIFIED
        or candidate == ascii_lower(tally_name)                    # candidate is the master lowercased — VERIFIED
        # NOT included: ascii_lower(candidate) == ascii_lower(tally_name).
        # That also accepts an UPPERCASE candidate against a lowercase master,
        # a direction never sent. See the third note below.
        or drop_one_trailing_space(candidate) == tally_name        # ONE trailing space — VERIFIED
        or candidate == tally_name.replace("-", " ")               # space for Tally's hyphen — VERIFIED
```

Three things this spelling is careful about, each of which was wrong in an earlier draft:

- **`drop_one_trailing_space`, not `rstrip(" ")`.** One trailing space was measured. `rstrip`
  removes every trailing space, so `accepts("A  ", "A")` becomes true on no evidence, and could
  bind a voucher to a master Tally would not have selected. Remove at most one.
- **The separator substitution is applied to `tally_name` only.** `tally_name="A-B"` accepts
  `candidate="A B"`; `tally_name="A B"` does **not** accept `candidate="A-B"`. That asymmetry is
  the entire point of the clause and is what a canonical form cannot express.
- **The case clause is directional, because the capture was.** The measurement sent a **lowercase**
  candidate against a master carrying uppercase. `ascii_lower(candidate) == ascii_lower(tally_name)`
  also accepts an **uppercase** candidate against a lowercase master, which was never sent — so the
  symmetric form asserts a second experiment, exactly as a canonical form does for the separator.
  An earlier draft admitted that in this note and left the symmetric clause in the predicate
  anyway; a qualification in the prose does not qualify the code beside it. Written as
  `candidate == ascii_lower(tally_name)`, the predicate now says only what was sent. Qualify it before
  building on it.

If a further direction is later measured, one clause is added and the table row changes. Until
then a directional predicate fails the way this section wants — it may refuse a pair Tally would
have accepted, which a human sees, rather than binding one Tally would reject.

**What a resolving fold may contain, and what it may not.** Only three transformations were
measured: ASCII case folding, **one** trailing space, and a hyphen matching a single space. A fold
is only as safe as its least-verified step, and every step beyond those three can merge names Tally
keeps apart — which posts to the wrong account, silently. Express them as the alternatives above
rather than as a canonical form: a fold that normalises first and compares once is symmetric, and
symmetry is exactly the property the separator result does not have.

| Transformation | State |
| --- | --- |
| ASCII case folding | **VERIFIED** — lowercase matched |
| supplying a **space** where the master has a **hyphen** | **VERIFIED** — `BRIDGE PROBE LEDGER A` matched `BRIDGE-PROBE-LEDGER-A` |
| supplying a **hyphen** where the master has a **space** | **UNVERIFIED here** — the reverse direction was never sent on this SKU. Measured **matched** on licensed 7.1 Silver, §9.4d |
| one trailing space ignored | **VERIFIED** |
| **two or more** trailing spaces ignored | **UNVERIFIED** — only one was sent |
| *leading* whitespace ignored | **UNVERIFIED here**. Measured **matched** on licensed 7.1 Silver, §9.4d |
| runs of internal whitespace collapsed to one | **UNVERIFIED here** — only a single space was tested. Measured **matched** on licensed 7.1 Silver, §9.4d |
| non-ASCII case folding (Devanagari, Tamil, Bengali, Turkish dotted I) | **UNVERIFIED** |
| **Unicode canonical equivalence (NFC/NFD)** | **MEASURED — folding it is wrong.** See below. |
| any other separator (underscore, en dash, `/`) treated as a space | **UNVERIFIED here**, and §9.4d splits it on licensed 7.1 Silver: `/` **matched**, underscore and en dash **rejected**. Not one row — do not fold them together |

**A wider result exists for a different SKU.** §9.4d re-ran this measurement on **licensed
TallyPrime 7.1** and found the gateway folds more than these rows establish. It is a separate
section on purpose: these rows are about Edit Log 7.0 Educational, and absorbing a licensed-Silver
result into them would silently widen the scope of a measurement nobody repeated here.

**The NFC/NFD row is the only one with evidence pointing the wrong way**, rather than no evidence
at all, and it is the one most likely to be folded in by accident.

`tally-matches-master-names-by-exact-codepoint` recorded the observation on
2026-08-19: a voucher naming a UI-created NFC ledger in its **canonically equivalent
NFD** spelling was
rejected — `EXCEPTIONS=1`, `LINEERROR` saying the ledger does not exist — while the NFC spelling
created it. A create with a programmatically-constructed NFD name returned `CREATED=1` and read
back with identical NFD codepoints, so storage is verbatim too. **The observed
instance matched these spellings by exact codepoints.** The checked-in encoding
provenance records only a TallyPrime EDU instance and date; it does not establish
release, port, or standard-versus-Edit-Log product identity for this observation.
Those classifications remain **UNVERIFIED**. This row therefore qualifies neither
§0's Edit Log 7.0 baseline nor any licensed SKU. A fold that normalises before comparing therefore resolves a name onto a master Tally
itself keeps apart — the precise failure this section exists to prevent.

**Why it needs saying twice.** This bug shipped, and the fold was then audited against this section
**twice** without anyone seeing it — `.nfc()` sat in the same expression both times. Canonical
equivalence reads as *decoding* rather than folding: the same characters, spelled two ways, nothing
an operator could type differently on purpose. So it never entered the audit as a row to check, and
every other row in this table is a **judgement** step — case, whitespace, separators. A reader
auditing a canonical form against a table of judgements finds nothing saying that normalising first
is a decision at all, concludes it is fine, and ships it.

> **A step that reads like decoding deserves the same evidence as a step that reads like folding.**
> Enumerate **every** operation in the comparison — normalisation, trimming, encoding conversion,
> case — not only the ones that look like judgements. The ones that look automatic are the ones
> that get audited by eye and missed.

Implementing only the verified rows fails in the direction that matters: it may *fail to match* a
pair Tally would accept, which surfaces as a refusal a human sees. Adding an UNVERIFIED row risks
the opposite — a silent match onto a different ledger — and adding the MEASURED row is known to
produce one. Qualify each independently, and note that the demo company this project reads carries
ledgers in three non-Latin scripts, so the non-ASCII case-folding row and the NFC/NFD row are both
reachable rather than theoretical.

> **RULE: prefer an exact spelling, and refuse an ambiguous fold. Never pick one.** The fold tells
> you which masters are *candidates*; it does not tell you which one Tally would choose, and one
> successful alternate-spelling experiment does not establish that a catalogue cannot hold both
> `A-B` and `A B`. Those collapse together here, and nothing measured says what happens then.

Bridge's own resolver encodes the **ambiguity discipline** to copy
(`src-tauri/src/agent.rs`): take the exact spelling if a candidate is exactly what was requested;
none is `ledger_not_found`; and **more than one is `ledger_ambiguous` — an error, not a choice.** A
comparison that returns the first match is the failure this rule exists to prevent.

**Copy its discipline, not its fold.** That resolver's `ledger_lookup_key` keeps only alphanumerics,
which is *looser* than anything `IMPLEMENTATION_GUIDE.md` §3.3b measured — it drops `&` outright,
so `A & B` and `AB` share a key.

Be exact about what was and was not tested there, because I was not. §3.3b sent
`ZZ Ram AND Sons Pvt Ltd` against `ZZ Ram & Sons Pvt Ltd` and it was **rejected** — that tested
*replacing* `&` with the letters `AND`. **Nobody has tested deleting `&`**, so whether Tally treats
`A & B` and `AB` as the same master is **UNVERIFIED**.

That cuts both ways and the rule below is written for it: a loose fold might merge masters Tally
keeps apart, or it might not, and neither is established. Resolving automatically on an untested
equivalence is the part that is unsafe — not the equivalence itself.

That loosening creates a hole the ambiguity rule cannot close, because **a sole candidate under a
loose fold is not a resolution.** Ask for `A & B` in a catalogue holding only `AB` and there is
exactly one candidate, no ambiguity to refuse, and the write goes to a master Tally would not have
matched. Uniqueness under a fold is only as meaningful as the fold.

> **RULE: resolve automatically only on an exact spelling, or on a fold no looser than §3.3b.** A
> looser fold may *suggest* — it is a good way to surface "did you mean?" — but its output is a
> candidate for a human to confirm, never a binding.

Both directions are live hazards, and they fail in opposite ways:

- **Too strict** (plain `==`) silently rejects a name Tally would have accepted. A binder that
  compared exactly refused **16 of 16** hyphenated masters on a real book, all of them near-misses
  it should have bound; and a tool comparing its suspense ledger exactly posted to suspense while
  reporting the row as resolved, dropping it from the very report it existed to appear in.
- **Too loose** (stripping every non-alphanumeric, say) may merge masters Tally keeps apart. The
  standing example is `A & B` against `AB` — and it is **hypothetical**: whether Tally treats those
  as one master is UNVERIFIED, for the reason two paragraphs above (§3.3b replaced `&` with `AND`
  and never tested deleting it). Stating it as fact here would make a resolver refuse, or demand
  confirmation for, a unique match Tally may well accept — the too-strict failure, arrived at
  through the too-loose warning.

  What *is* established is the shape of the risk, and it does not need the example to be true: a
  fold used for *lookup* may be looser than §3.3b deliberately, but it must then refuse an
  ambiguous result rather than pick one, and a sole candidate under a loose fold is not a
  resolution.

**Consequence for anything that generates a file.** Abbreviation, symbol expansion and
pluralisation are **not** normalised away: `AND` for `&`, a missing suffix word and a singular for a
plural are all rejected. Those have to be resolved *before* the file is generated — no amount of
comparison at write time recovers a name the operator shortened.

**Scope — and it is narrower than the promotion made it look.** This measurement is inherited from
`IMPLEMENTATION_GUIDE.md` §3.3b, dated 2026-07-30, which belongs to this document's §0 baseline:
**TallyPrime Edit Log 7.0 in Educational mode.** Not licensed, not standard TallyPrime. I first
wrote "one licensed instance" here, which would have let a reader treat master-name matching as
qualified on the SKU they are actually writing to.

So: **ledgers, on Edit Log 7.0 Educational. Licensed and standard TallyPrime are UNVERIFIED.**
Whether stock items, groups and voucher types match by the same rule is UNVERIFIED too, and §3.3b
says nothing about voucher numbers — a fold shared between master names and voucher numbers is
assuming something nobody has measured.

### 9.4d Master-name matching on **licensed** TallyPrime 7.1

**Superseded as generic binding authority, 2026-09-12.** The observations below remain
an exact record for their one licensed 7.1 instance, company, ledger class and import-time
operation. They do not authorize a scope-free `MasterCatalog` to bind a folded spelling:
that constructor carries none of the product, release, endpoint or approval information the
measurement requires. Generic binding therefore presents every folded result as a candidate
and requires operator selection plus exact revalidation; it must not treat these directional
observations as a symmetric, portable canonicalization rule.

**VERIFIED 2026-09-12**, and it widens §9.4b rather than confirming it. §9.4b is inherited from a
2026-07-30 measurement on **Edit Log 7.0 Educational** and marks licensed TallyPrime UNVERIFIED.
This is that measurement re-run on the SKU this project actually writes to: **TallyPrime 7.1,
licence tier silver, `education_mode=false`**, ledgers, one lab company.

**Method is §9.4b's own.** Import a voucher naming a folded spelling of a ledger that exists, and
let Tally answer: a created voucher means the name resolved, a `LINEERROR` naming that ledger
means it did not. Twelve variants in the first run and six more in the second described below, one
voucher each, then the **day book was read back** to record which master each voucher actually
posted against — the counters alone would not have said. Every created voucher was then deleted by
`REMOTEID` and the day read back empty (eight from the first run, two from the second).

| Supplied against a live master | Licensed 7.1 Silver | §9.4b on Educational |
| --- | --- | --- |
| exact | **matched** | matched |
| ASCII lowercase | **matched** | matched |
| one trailing space | **matched** | matched |
| a **space** where the master has a **hyphen** | **matched** | matched |
| a **hyphen** where the master has a **space** | **matched** | *UNVERIFIED* |
| leading whitespace | **matched** | *UNVERIFIED* |
| an internal whitespace run collapsed | **matched** | *UNVERIFIED* |
| a **slash** where the master has a **space** | **matched** | not sent |
| an **en dash** where the master has a space | **rejected** | *UNVERIFIED* |
| an **underscore** where the master has a space | **rejected** | *UNVERIFIED* |
| `AND` for `&` | **rejected** | rejected |
| a **missing** suffix word | **rejected** | rejected |
| an **added** suffix word | **rejected** | not sent |
| **NFD** against an NFC master | **rejected** (but see the 2026-10-02 note under Fixtures) | not sent |

**One row here was mislabelled and is corrected.** The first run of this probe recorded `AND` for
`&` as rejected, but what it actually sent was a name with `AND CO` **appended** — against a master
carrying no `&` at all. That measures an added suffix, not a substitution, and the label was wrong
even though the verdict happened to be. It was re-run against `Profit & Loss A/c`, a reserved
ledger present in every company:

| supplied against live `Profit & Loss A/c` | result |
| --- | --- |
| `Profit & Loss A/c` | **matched** — control |
| `profit & loss a/c` | **matched** — case folds on a name carrying `&` and `/` |
| `Profit AND Loss A/c` | **rejected** — the substitution, now measured here |
| `profit and loss a/c` | **rejected** |
| `Profit & Loss` | **rejected** — a missing suffix word |
| `Profit & Loss A/c AND CO` | **rejected** — an added suffix word, what the first run really sent |

So §9.4b's abbreviation findings hold on licensed 7.1 Silver as well, and this section now says which
of them it measured rather than which it meant to.

**Composition was measured separately, because twelve single-axis results do not license it.**
Each row above is **one** transformation away from exact, so together they say each transformation
works alone and nothing about applying several at once — which is exactly what any fold does. Two
reviewers raised that independently, and it was worth a second run rather than an argument. Eight
more variants, same method, same readback and deletion:

| supplied | axes stacked | result |
| --- | --- | --- |
| `MB PILOT ALPHA (5550001001)` | control | **matched** |
| `  mb pilot alpha (5550001001)  ` | case + leading + trailing | **matched** |
| `mb-pilot-alpha-(5550001001)` | case + hyphen-for-space | **matched** |
| `  mb-pilot-alpha-(5550001001)  ` | case + hyphen + leading + trailing | **matched** |
| `MB/PILOT  ALPHA (5550001001)` | slash + collapsed run | **matched** |
| `mb-pilot alpha/(5550001001)` | case + hyphen + slash, mixed in one name | **matched** |
| `  mb-pilot/alpha  (5550001001) ` | all five at once | **matched** |
| `  mb probe  ledger a ` against `MB-PROBE-LEDGER-A` | case + space-for-hyphen + surrounding + run | **matched** |

All eight posted against the intended master, confirmed by day-book readback.

**Superseded interpretation, 2026-09-12.** The rows above remain the scoped Silver 7.1
observations. They do **not** license a generic symmetric or canonical separator fold: the
measured slash direction is a slash in the supplied name reaching a space in the live master;
the reverse direction was not sent. A scope-free binder must therefore keep all folded spellings
candidate-only and require operator selection plus exact revalidation. The earlier statements
that `space`, `-`, and `/` are interchangeable, or that a canonical form is licensed, are
withdrawn as binding authority rather than erased from the probe history.

**What remains measured in this scope.** The listed forward slash-to-space case, the recorded
hyphen and whitespace cases, and the rejected en dash, underscore, abbreviation, suffix, and
NFD cases are observations of this one operation (the NFD case is now unsupported; see the
2026-10-02 note under Fixtures). They do not generalize across product, tier,
object class, direction, or caller.

> **RULE: use only the recorded directional alternatives; do not fold separators into a canonical
> form.** The slash result is candidate `/` against master space, not the reverse. An en dash and
> an underscore were rejected in their recorded directions, so a fold that treats punctuation or
> separators as a class is wider than the gateway and will merge masters it keeps apart.

That is the trap §9.4b warned about, arriving from the other side: the danger was never only that
a reader would fold too much, it was that "normalises separators" hides both the particular
substitutions and their directions. Nothing about a separator's appearance predicts which comparison
the gateway accepts.

**Canonical equivalence is still refused**, consistent with the exact-codepoint finding recorded
elsewhere in this document: an NFD spelling of an NFC ledger does not resolve. A fold that
normalises before comparing merges masters this gateway keeps apart.

> **2026-10-02:** on licensed 7.1 this sentence rests on the NFD row, which is now unsupported (see
> the note under Fixtures). The exact-codepoint evidence that remains is §9.4b's 2026-08-19
> observation, on an unclassified Education instance.

**Scope.** One instance, one build, one licence tier, **ledgers only**, one company, and the
measurement is of *import-time* name resolution — not collection filters, not stock items, groups
or voucher types, and not voucher numbers. §9.4b's Educational scope stands as its own row; this
does not retire it, and where the two disagree they disagree about different SKUs rather than
about the same one.

**Fixtures.** `MB-PROBE-LEDGER-A` and `MB CAFÉ PROBE` remain in `BRIDGE CORPUS OPENING` under
`Suspense A/c`, carrying no balances, so this is repeatable. They post-date the catalogue digest
recorded in `TEST_CORPUS.md` §9.2.

> **Scoped correction, 2026-10-02: `MB CAFÉ PROBE` is not stored with an É.** A Ledger collection
> read of `BRIDGE CORPUS OPENING` on licensed 7.1 Silver returned that ledger's name, in both its
> `NAME` attribute and its `NAME.LIST`, as `MB CAF` + U+00C3 + U+0089 + ` PROBE`: the UTF-8 bytes of
> É stored as two Latin-1 characters (mojibake). It cannot serve as an NFC master. Which ledger the
> NFD row above was sent against is not recorded, but this is the section's only accented fixture;
> if it was this one, that row compared NFD with a
> mojibake name, and "rejected" carries no evidence about canonical equivalence: an NFD spelling of
> É fails against `Ã` + U+0089 whatever Tally does with NFC and NFD. Qualifying 9.4d needed this ledger,
> so treat the licensed-7.1 NFD row as **unsupported**. What remains is the 2026-08-19 observation in
> §9.4b, scoped there to an unclassified Education instance and to no licensed SKU.
> **Confidence: PARTIAL** (one read of one ledger).

**The ledger itself sent as a `Create`: six folded spellings altered the existing ledger, a name equal to an alias was refused, a name equal to a group's created. Measured 2026-10-12, licensed TallyPrime 7.1 Silver on Windows (`education_mode=false`), one synthetic company loaded alone, one run of each case. Confidence: PARTIAL.** Branch `lab/masters-m1-answers`, `e783e7cb` (not for merge; its requests are on `lab/masters-m1-requests`, `47aed0a8`), bridge#690. Every figure below was read from the branch's 95 answers with an XML parser, after the `&#4;` references and raw control characters a strict parser refuses were replaced in memory, and each answer's size equals its `CONTENT-LENGTH`.

The rows above import a voucher that names a folded spelling. These send the ledger: a gateway import (`Import Data`, `REPORTNAME` `All Masters`, no import option) of one `LEDGER` with `ACTION="Create"`, carrying the spelling as its `NAME` attribute and `NAME` element, a `PARENT` and an `ISBILLWISEON` that both differ from the existing ledger's, and nothing else (the `REMOTEID` row adds that one attribute). The company's `ALTMSTID` and a ledger list with each row's `ALTERID` were read after every one.

| Supplied in the `Create` | The ledger in the book | Answer | Read after |
| --- | --- | --- | --- |
| a name no ledger carried (control, twice) | none | `CREATED` 1 | a new ledger |
| the exact name (control, twice) | the same name | `ALTERED` 1 | the same GUID; parent and bill-wise flag as sent |
| all capitals | mixed case | **`ALTERED` 1** | the same GUID; parent and flag as sent; own name now in capitals |
| two spaces between two words | one space there | **`ALTERED` 1** | the same; own name now with two spaces |
| a **space** where the ledger has a **hyphen** | `Dash-Target` | **`ALTERED` 1** | the same; own name now with the space |
| a **space** where the ledger has a **slash** | `Slash/Target` | **`ALTERED` 1** | the same; own name now with the space |
| a space **removed** (`FreshParty`) | `Fresh Party` | **`ALTERED` 1** | the same; own name now without the space |
| full stops **removed** (`Pvt Ltd`) | `Pvt. Ltd.` | **`ALTERED` 1** | the same; own name now without them |
| the exact name, with a `REMOTEID` attribute that no earlier request of the run carried | the same name, keyed on screen | `ALTERED` 1, no `LINEERROR` | the same GUID; parent and flag as sent; its two aliases kept |
| a name equal to another ledger's **alias** | a ledger with two aliases | **`ERRORS` 1**, `LINEERROR` `Duplicate Entry!`, every other counter 0 | that ledger unchanged; `ALTMSTID` did not move |
| a name equal to a **group's** name | a group, no ledger | `CREATED` 1 | a new ledger; the group's row unchanged |

In every `ALTERED` 1 row `CREATED` read 0 and every other counter 0, `ALTMSTID` stepped by 1, the ledger's `ALTERID` took that mark, and no ledger row was added. In the six folded rows that is §9.4g's overwrite, reached through a spelling no ledger carried, and the row's `NAME` attribute still held the earlier spelling in the read after the `Create` (§9.4h).

- **Against the voucher rows above.** A space for a hyphen and a doubled space went the direction the voucher rows went (the composition rows carry a doubled space in the supplied name). Capitals were sent against a mixed-case ledger, where the voucher rows sent lowercase. A space where the ledger has a slash is the direction the voucher runs did not send: they sent a slash where the master has a space. A removed space and removed full stops are in neither voucher table. No voucher was imported in this run, so it adds no voucher row, and the rule above against a canonical separator fold is unchanged: every variant here was sent in one direction, once.
- **The existing ledgers.** Those of the capitals, two-space, hyphen and slash rows were keyed on Tally's ledger creation screen (from the branch's report, not from an answer); `Fresh Party` and `Pvt. Ltd.` were created by request earlier in the run.
- **Not established:** the opposite direction of any variant; an en dash, an underscore, other punctuation, leading or trailing spaces, an accented letter; two variants in one name; a `Create` in a folded spelling that carries an opening balance or any field beyond the parent and the bill-wise flag; a spelling that folds to two existing ledgers (§9.4e); whether the `REMOTEID` was stored (the ledger lists read after that `Create` do not fetch it); a group, a stock item or another master sent the same way; Gold and Education; other releases.


### 9.4c Real catalogues carry families a partial name cannot separate

**VERIFIED 2026-09-10** for the counts, across 16 loaded companies on both lab instances; the rule
built on them is PARTIAL. `TEST_CORPUS.md` §9.1 carries the procedure, the per-company figures and
what they do not cover.

Live books name parties in **sequentially-numbered families** — one observed catalogue runs a single
prefix across more than a hundred ledgers that differ only in a trailing number. A source name that
is a truncation of one of them reaches the whole family and distinguishes no member of it.

**Why that is a protocol-level fact and not an implementation detail:** any client matching a
supplied name against a read catalogue meets it, and the tempting response — offer the first N and
let a human pick — is measured wrong. Listing an arbitrary capped slice of such a family **put the
intended master outside the offered list about a third of the time** (present in 65.6% of lists,
against 100% once families beyond the cap were withheld and counted instead).

> **RULE: where a supplied name reaches a family it does not separate, report the count and withhold
> the list. An arbitrary slice of a family is not a shortlist — it is a wrong answer that looks like
> a shortlist.**

The scope is narrow and matters: the catalogue side is live, and every *source* name in the
measurement is a fabricated mutation of a live name. It measures the rule against real naming
habits, not against real operator input.


### 9.4e When fold-equal ledgers coexist, an import binds the exact name

**VERIFIED 2026-09-26, licensed TallyPrime 7.1 Silver** (`education_mode=false`). One synthetic company, one run of each step. **Confidence: PARTIAL.**

§9.4b and §9.4d measure a folded spelling against **one** live ledger. This measures an import naming one of **two** ledgers whose names fold equal. The twins differed by a trailing CR LF (written as `&#13;&#10;`; see the encoding paragraph below), and in one case also by ASCII case.

**Tally lets such twins coexist.** A gateway ledger `Create` for the second of each pair returned `CREATED 1`, `ALTERED 0`, three times:
- plain after the CR LF name;
- the CR LF name after plain;
- a lowercase CR LF name after an uppercase plain one.

A twin that differs by a trailing CR LF is therefore a second master, not a silent Alter of the first (contrast §9.4). A name that differed by case alone altered the existing ledger (2026-10-13, below).

Every voucher below was imported as a file over the gateway, with no errors. The ledger it posted to was read back per ledger GUID.

| Order of creation | Name the voucher carried | Posted to |
| --- | --- | --- |
| CR LF ledger first, then plain | the CR LF name | the **CR LF** ledger |
| plain first, then the CR LF ledger | the plain name | the **plain** ledger |
| uppercase plain first, then lowercase CR LF | the uppercase plain name (a Payment) | the **uppercase plain** ledger |
| uppercase plain first, then lowercase CR LF | the lowercase CR LF name | the **lowercase CR LF** ledger, the one created **second** |

**When a ledger carries exactly the imported name, the import posts to it**, and creation order does not decide. In the first three rows the matched ledger was also the older twin. The last row names the newer one and still posts to the exact match. That voucher was a probe: a file built for the uppercase ledger, before the twin existed, with its one `LEDGERNAME` then changed to the lowercase CR LF name. `verify_import` against the built batch reported it `posted_divergent`, naming both ledgers.

**Not measured in that run:**
- a name that matches **neither** twin exactly, only folding to both (measured on 2026-10-13, below);
- twins made or edited in Tally's own screens (two screen attempts on 2026-10-13, below);
- the fold-twin behaviour on Gold and Education (the CR LF block below measures an encoding on Gold, not twins).

**A name that only folds to both twins landed on one of them; a case-only Create altered; an alias reached its ledger. VERIFIED 2026-10-13, licensed TallyPrime 7.1 Silver on Windows, one synthetic company, one run of each step. Confidence: PARTIAL.** Branch `lab/626-twin-answers`, `a283cd3c`, bridge#626; every figure was read from the answers with an XML parser.
- **The fold-only name.** The company held a ledger whose name ends in CR LF. A second ledger with the same name and no line break was created by request (`CREATED` 1; its own GUID; the first unchanged). A Payment was then imported whose debit named the ledger in capitals with no line break, which equals neither name and folds to both. It answered `CREATED` 1, and its debit entry read back with the name of the ledger **without** the line break, the one ledger row whose `NAME` attribute equals it. So a name equal to neither twin was accepted, and nothing in the import's answer named the ledger it landed on.
- **Case alone.** With a ledger named in capitals in the book, a `Create` naming it in small letters under another group answered `ALTERED` 1, `CREATED` 0: the same GUID, its group changed, the row's `NAME` attribute still in capitals and its own name (the `NAME` under `LANGUAGENAME.LIST/NAME.LIST`) in small letters. §9.4g measured a `Create` on the same spelling altering the ledger. So a ledger's own name changed here, through a `Create` in another case; in the captured books of §9.4h, which describes rows whose attribute and own name differ, only the attribute was seen to change. The request carried a name and a group only. No pair differing by case alone was made.
- **An alias.** After an alias was added (on one of Tally's own ledger screens, by the branch's notes, which do not say which), the ledger read back with a second `NAME` element. A Payment imported with the alias as its ledger name answered `CREATED` 1 and read back under the ledger's own name.
- **From that branch's notes, not from an answer:** the ledger creation screen refused a name differing by case alone from an existing ledger ("Name already exists."), and a name pasted into it with a trailing CR LF was stored without the line break.
- **Not established:** both creation orders of each pair; an alias that only folds equal to another ledger's name; a balance read of either ledger (which ledger a voucher landed on is read from the voucher entry's name); Gold and Education; other releases.

**For a trailing CR LF, exact bytes decided in both creation orders. VERIFIED 2026-11-02, licensed TallyPrime 7.2 Silver, one synthetic company, two pairs, one sitting. Confidence: PARTIAL.** Branch `lab/626-r2-twin-answers`, `c42884e7`, bridge#626. Every name was read from the answers with an XML parser, with CR protected so the parser could not normalise it.
- **The pairs.** One pair was created plain name first, the other CR LF name first, by request. Each create answered `CREATED` 1, `ALTERED` 0. Each ledger kept its own GUID, the first of each pair was unchanged by the second, and each ledger's `NAME` attribute and `NAME` element held the same bytes.
- **The vouchers.** Four Payments, one naming each ledger with `&#13;&#10;` for the break, each answered `CREATED` 1. Each debit entry read back with the bytes sent, and those matched exactly one ledger row.
- **`PARTYLEDGERNAME`.** Tally read it back as `Cash`, the credit ledger, on all four, though each file named the twin. The ledger entries are what this run used.
- **Not established:** a name equal to neither twin (the 2026-10-13 run above, on 7.1); case twins; alias twins; twins made on Tally's screens; Gold, other releases, any other book.

**Through Bridge's own path, each Payment moved the ledger it named and no other. VERIFIED 2026-11-02, licensed TallyPrime 7.2 Silver, one synthetic company, two pairs, one sitting. Confidence: PARTIAL.** Branch `lab/626-r3-answers`, `7d506fe4`, bridge#626. The pairs were seeded by request, one in each creation order, under Indirect Expenses and Indirect Incomes.
- **The vouchers.** Four Payments went through `build_import_xml` and `post_import`, each debiting one ledger of a pair and crediting one bank ledger. Each debit entry read back with the bytes sent.
- **The balances.** Each ledger's closing balance moved by its own Payment and no other, and the bank's was their sum. So the landing holds at the balance as well as at the entry.
- **The dialog.** Each one named both ledgers of the pair, its group, and which is used. A twin created with the dialog open was refused as `ledger_has_folded_twin` when it was answered, and nothing was attempted.
- **`PARTYLEDGERNAME`.** Bridge's file names the debit ledger of a Payment here, so it named the pair; Tally read it back as the bank ledger, as in the run above. No row has a pair as the ledger read back as the party.
- **`verify_import`.** It answered `posted_verified` for each voucher. That this rests on the entries' bytes was read from the code, not measured apart from the entries above.
- **Not established:** any voucher type but a Payment; a pair on a credit leg, or as a Receipt's party; a pair on a bill-wise ledger or an invoice line; the dialog's totals form; the other limits of the run above.

bridge#708 has Bridge refuse to build or post against a ledger that has a folded twin (`ledger_has_folded_twin`). Neither the 2026-10-13 run nor these change that. Since bridge#626 the one exception is the shape measured above: two ledgers that differ only by a trailing CR LF, named by one's exact bytes on the debit side alone of a Payment, off bill-wise, with the approval dialog naming both. Every other shape stays refused. Releases other than 7.1 and 7.2 Silver are admitted without a row of their own; `verify_import` compares the entry's bytes after the post, so a wrong landing there would be caught, not prevented.

**Encoding a CR LF in a master name: `&#13;&#10;`. VERIFIED on one run (licensed TallyPrime 7.1
Gold, one client book, 2026-09-28).**
- **Vouchers.** A ledger whose stored name ends in CR LF was named with the CR LF written as
  `&#13;&#10;` inside `LEDGERNAME` and `PARTYLEDGERNAME`. 6 vouchers returned `CREATED`, and
  `ledger_movement` on that ledger then showed exactly those 6.
- **Masters.** The same encoding was reported to work in the `NAME` attribute of a ledger `Alter`
  (§9.4). No read-back of that `Alter` is recorded, so this clause is **PARTIAL**.
- **Bridge.** Bridge's import file writes CR and LF this way (`xml_escape`, bridge#626).
- **Not sent.** A raw CR LF was not sent. XML 1.0 normalises a raw CR LF in content to LF, so a
  raw line break would name a ledger the book does not hold; that is **UNVERIFIED** against Tally.
- **Confidence.** VERIFIED for the 6 vouchers, because `ledger_movement` read back exactly those 6.
  The `Alter` clause is PARTIAL (reported, not read back). It is one session on one client book, so
  **Confidence: PARTIAL** beyond it.

### 9.4f A `$Name` filter folds ASCII case, not accented capitals

**Confidence: PARTIAL.** Measured on 2026-10-02, licensed TallyPrime 7.1 Silver (`education_mode=false`), on one
synthetic company and one ledger, in one direction: the accented letter is stored lower-case and asked for
upper-case.

§9.4b and §9.4d measure ASCII case on **import**. This measures a Ledger collection filtered by the TDL formula
`$Name = "<name>"`. The stored name was `Näive Chemicals &amp; Co.`: the `&amp;` is literal text in the name, and
the `ä` is precomposed (U+00E4). The variants were built from the name as captured earlier from this company,
which an Object export read back byte-for-byte before any filter was sent. Each request's codepoints were
asserted, and its UTF-16 encoding was round-tripped, before it was sent. A match was judged by the ledger's GUID.

| asked | matched |
| --- | --- |
| the stored name | **yes** |
| ASCII letters upper-cased, `ä` unchanged (`NäIVE CHEMICALS &AMP; CO.`) | **yes** |
| fully upper-cased, `Ä` (U+00C4) | **no** |
| the same, with `Ä` decomposed (`A` + U+0308) | no |
| accents removed (`Naive …`) | no |
| a name the book does not hold | no |

All four non-matches returned the same well-formed empty collection, with no `LINEERROR`, so each one is an answer
and not a failed request.

> **RULE: do not treat two names that differ in the case of a non-ASCII letter as one name.** Tally's `$Name`
> equality did not, in the one direction measured, and nothing else measured shows Tally doing so. This adds no
> licence to ASCII case beyond what §9.4b and §9.4d already scope (bridge#1076).

**Not measured:**
- the upper-case-stored direction: the only candidate found (the twelve ledgers under one parent in one company
  were read) is stored as mojibake (see the 9.4d correction), and sending its control character inside a TDL
  formula was not attempted;
- import-time resolution of an accented capital;
- an Object export looked up by a name the book does not hold: its failure mode is unknown, so the variants were
  sent as filters, which fail in band;
- other letters (ß, dotless i) and other builds.

### 9.4g A ledger `Create` on an existing name replaced its parent, bill-wise flag and opening balance

**Measured 2026-10-02, licensed TallyPrime 7.1 Silver** (`education_mode=false`). Synthetic company
`BRIDGE AMEND LAB`, three runs, one run each: the case below and the two follow-up runs (the
`IMPORTDUPS` runs near the end are counted separately). **Confidence: PARTIAL.**

§9.4 measured an identical re-send. This measures a `Create` with the **same name**, whose fields
differ from the existing ledger's. Each request below, except the `IMPORTDUPS` runs near the end,
was a gateway import (`Import Data`, `REPORTNAME` `All Masters`) sent with no import option in
`STATICVARIABLES`, so Tally applied its default handling.

1. **The setup.** A new ledger `Create Probe 02` was created: `PARENT` `Sundry Creditors`,
   `ISBILLWISEON` `Yes`, `OPENINGBALANCE` `-1000.00`, and no bill allocations.
   - Tally answered `CREATED 1`, every other counter 0, and no `LINEERROR`. The operator watching
     Tally's screen reported no dialog.
   - The company's master mark (`ALTMSTID`) stepped by 1.
2. **The `Create` on that name, with all three fields changed together.** It sent `PARENT`
   `Indirect Expenses`, `ISBILLWISEON` `No` and `OPENINGBALANCE` `-2500.00`.
   - Tally answered `CREATED 0, ALTERED 1`, every other counter 0, and no `LINEERROR`.
   - `ALTMSTID` stepped by 1 again. The ledger kept its GUID and `MASTERID`; its `ALTERID` advanced.

**After the `Create`, all three fields held the supplied values:**

| Field | Before (as created in step 1) | Sent in step 2 | After (read back) |
| --- | --- | --- | --- |
| `PARENT` | `Sundry Creditors` | `Indirect Expenses` | `Indirect Expenses` |
| `ISBILLWISEON` | `Yes` | `No` | `No` |
| Opening balance | `-1000.00` | `-2500.00` | `-2500.00` |

The "Before" values were read back after step 1. A date-less `Ledger` collection read showed all
three fields. A trial balance read showed the parent and the opening.

**The new opening, read two ways.**
- Two trial balance reads through ComplyEaze Bridge 0.4.1's `trial_balance` tool, for April 2025
  (the company's first month), taken at 16:04:39Z before the `Create` and 16:06:01Z after it, show
  the opening as `-1000.00` and then `-2500.00`.
- A `Ledger` collection read with `SVFROMDATE` and `SVTODATE` both set to the company's books-from
  date shows `-2500.00`. It was taken after the `Create` only.

**Read the opening at a stated date.** The same `Ledger` collection read **without** date variables
returned `OPENINGBALANCE` `0.00` for this ledger after the `Create`. Before it, under `Sundry
Creditors`, the same date-less read returned `-1000.00`.

The cause was not isolated. It may be either of these:
- the date-less read reporting the opening at the start of the loaded period (by analogy with §5.5);
- the ledger now sitting under a nominal group (§5.5's 2026-09-06 correction).

Either way, a date-less read showed a replaced opening as `0.00` (observed once). Read an opening at
a stated date (IMPLEMENTATION_GUIDE I11).

**What this means, on this run:**
- a `Create` with the same name and a changed parent, bill-wise flag and opening did not fail;
- it ended with all three at the supplied values;
- the counters reported it only as `ALTERED 1`.

IMPLEMENTATION_GUIDE §3.6 and `PROMPT_PLAYBOOK.md` Phase 4 step 3a hold the workflow that must
prevent it. Step 3a already asserted that such an overwrite replaces a ledger's group and opening
balance; this is a measurement of that case.

**Two follow-up runs, one variable each** (2026-10-02, the same company, one run each, lab). Each
used a new ledger under `Sundry Creditors`, with bill-wise `Yes` and an opening of `-1000.00`. The
opening was read at the books-from date, before (right after the ledger was created) and after.
- **Only the opening changed.** A `Create` with the same name, the same parent and bill-wise flag,
  and `OPENINGBALANCE` `-2500.00` answered `ALTERED 1`. The opening became `-2500.00`; the parent
  and bill-wise flag were unchanged.
- **The opening omitted.** A `Create` with the same name, parent and bill-wise flag and no
  `OPENINGBALANCE` element answered `ALTERED 1`. The opening stayed at `-1000.00`; the parent and
  bill-wise flag were unchanged.

So, on these runs, a supplied opening replaced the existing one, and an omitted opening was kept.
In the first of the two, the date-less read agreed with the dated one (`-2500.00`), on a
balance-sheet ledger. So the date-less `0.00` did not recur on a balance-sheet ledger (one run). That
fits the nominal-group candidate above; it does not isolate it.

**Object export.** A `TYPE=Object`, `SUBTYPE=Ledger` export, whose `FETCHLIST` held `FETCH` `*`,
showed `PARENT` and `ISBILLWISEON`. It never showed:
- `OPENINGBALANCE`, which was checked while the opening was `-1000.00`;
- `ALTERID`;
- `GUID`.

So a diff of it could show a change to the parent or the bill-wise flag, but not to the opening
(inferred from the fields it carried, one run).

**`IMPORTDUPS` `@@DupIgnoreCombine` was counted as `ALTERED`, not `IGNORED`, in both envelopes —
PARTIAL, one run per envelope plus a case variant** (2026-10-02 UTC, the same company).
- **What Tally documents.** Tally's developer reference ("Case Study I", written for Tally.ERP 9
  Release 6) puts an `IMPORTDUPS` static variable in a master import. For a ledger whose name
  already exists, it names three system formulae for the treatment of the imported opening
  balance, and describes `DupIgnoreCombine` as ignoring the ledger if it exists. It does not say
  whether TallyPrime honours the variable over the HTTP gateway.
- **What was sent.** Each run re-sent an identical ledger `Create` for a ledger the company already
  held, with no opening balance, and with `<IMPORTDUPS>@@DupIgnoreCombine</IMPORTDUPS>` in
  `STATICVARIABLES`.
- **In Bridge's `Import Data` envelope:** Tally answered `ALTERED 1`, every other counter 0. A
  second spelling, `@@DUPIGNORECOMBINE`, answered the same. Tally's TDL reference documents
  formula names as case-insensitive, so this very likely tested one value, not two.
- **In the documented envelope** (`TALLYREQUEST` `Import`, `TYPE` `Data`, `ID` `All Masters`,
  `DESC` and `DATA`, no `REPORTNAME`): Tally answered `ALTERED 1`, every other counter 0.
  - Two synthetic companies were loaded (a loaded-company read listed two, before and after). The
    request named the ledger's company in `SVCURRENTCOMPANY`; the other company was Tally's
    current company, per the operator's word, not observed.
  - The named company's master mark (`ALTMSTID`) stepped by 1, and the other company's did not, so
    the import landed in the named company.
  - The answer came as an `ENVELOPE` with a `HEADER` (`VERSION 1`, `STATUS 1`), then
    `BODY/DATA/IMPORTRESULT`, with the company's `CMPINFO` under `DESC`, not as §9.1's bare
    `RESPONSE`.

So, on these runs, `@@DupIgnoreCombine` did not stop Tally from counting the `Create` as an
alteration of the existing ledger, in either envelope. The re-send was identical, so no field could
tell an ignore from an alteration; the evidence is the counter (`ALTERED 1`, `IGNORED 0`). In the
documented envelope the master mark's step of 1 is consistent with that; what an ignore does to the
mark was not measured.

**A ledger `Create` of a new name carrying an opening balance, on TallyPrime 7.2 — VERIFIED for the
import answers and the marks, on one book, one release and one sitting; PARTIAL for the
`trial_balance` read-back, which is taken from the lab's results table** (measured 2026-11-04,
licensed TallyPrime 7.2 Silver, `education_mode=false`). This is the case of step 1 above, a new
name with an opening, not the `Create` on an existing name that this section's heading is about;
§9.4i and §9.4k hold other measured `Create`s of a new name. Sheet `lab/738-a-sheet` at `7795e0b9`;
answers `lab/738-a-answers` at `f6dbe046` (not for merge). The company, `BRIDGE ACCURACY LAB`, was
new and synthetic: created on Tally's screen for this run, with books from 1 April 2025 and every
other setting at Tally's default, and loaded alone. Each request is the text the lab writer's master
import renders (the `lab-writes` build's builder, through the protocol crate's ledger `Create`
message), sent once with `curl` and not through ComplyEaze Bridge's approved dispatch: an
`Import Data` envelope, `REPORTNAME` `All Masters`, the company in `SVCURRENTCOMPANY`, and no import
option.

- **One ledger.** The request held one `LEDGER` with `ACTION="Create"`: `ACC Creditor 01`, `PARENT`
  `Sundry Creditors`, `ISBILLWISEON` `No`, `OPENINGBALANCE` `1000.00`.
  - Tally answered `CREATED 1`, every other counter 0, `LASTVCHID` 0 and `LASTMID` 0, with no
    `LINEERROR`. Tally's screen showed the Gateway and no dialog.
  - `ALTMSTID` stepped by exactly one, 207 to 208. Neither marks answer carried `ALTVCHID`.
  - ComplyEaze Bridge's `trial_balance` tool, for 2025-04-01 to 2026-03-31, listed the ledger under
    `Sundry Creditors` with opening `1000.00` present, debit and credit `present_empty`, and
    closing `1000.00` present. The lab's table reads the positive figure as the credit side in
    Tally's sign; step 1 above sent `-1000.00` under the same group, and neither run compared the
    two. The other two rows were Tally's own Cash and Profit & Loss A/c, each with opening 0.00.
- **Fourteen ledgers in one request**, sent next, to the same company. Eleven carried an
  `OPENINGBALANCE`, of either sign, under `Sundry Creditors`, `Sundry Debtors`, `Unsecured Loans`
  and `Fixed Assets` (from `-5000.00` to `4000.00`, including `1.00` and `-1.01`). Three omitted the
  element: one under `Sundry Creditors`, one under `Indirect Expenses` and one under `Indirect
  Incomes`. All were bill-wise `No`.
  - Tally answered `CREATED 14`, every other counter 0, with no `LINEERROR`; `ALTMSTID` went from
    208 to 222.
  - No `trial_balance` read was taken between this request and the six Journals imported next (the
    marks were read). After those Journals, `trial_balance` for the same period listed all 15
    ledgers, each matching the sheet's table of expected rows by parent, opening, period debit,
    period credit and closing. The tool gave each period debit as a negative figure and each period
    credit as a positive one.
  - The ledger under `Sundry Creditors` that was sent with no `OPENINGBALANCE` read back with
    opening `0.00` and closing `present_empty`.
  - The read's opening total was 0, as the openings of the two requests taken together are (the
    fourteen alone sum to `-1000.00`).

The requests, Tally's import answers and the marks answers are on the answers branch byte for byte:
the requests as the sheet branch holds them, with the send log recording the sha256 of each file
sent. The `trial_balance` answers carry the company number and stayed on the lab PC; the branch
records the sha256 of each answer's `result` member as canonical JSON, so every `trial_balance`
value above is from the lab's results table. So are the release, the edition, the date, the
company's setup and what Tally's screen showed; the status answer also stayed on the lab PC.

So, on this book, a ledger `Create` of a new name carrying an `OPENINGBALANCE` was counted as one
create and read back through `trial_balance` with the opening as sent; the master mark moved by
one for the one ledger and by 14 for the fourteen. It does not show:
- a repeat of step 1's request: step 1 sent bill-wise `Yes` and `OPENINGBALANCE` `-1000.00`; these
  sent bill-wise `No`;
- the ledger's GUID or `ALTERID`, the mark's step for each of the fourteen, or that nothing else
  changed: no ledger or group list was read;
- the fourteen before any voucher: `trial_balance` first read them after the six Journals;
- the opening through a `Ledger` collection read, with or without date variables: the read-back is
  the `trial_balance` tool alone;
- the `Create` on an existing name on 7.2: the overwrite above is still measured on 7.1 only;
- a second company, sitting or release; Gold or Education.

**Not measured, for the `Create` on an existing name (the 7.1 runs above):**
- whether the parent and the bill-wise flag each change on their own: in the first run they changed
  together, with the opening, and the parent moved from a balance-sheet group to a nominal group;
- a parent change within balance-sheet groups;
- a `Create` that omits `PARENT` or `ISBILLWISEON`;
- an `OPENINGBALANCE` of `0` or an empty element (only an omitted element was measured);
- an opening-only change on a ledger under a nominal group;
- an omitted opening in a `Create` that also changes the parent or the bill-wise flag;
- a folded spelling of the name that carries an opening balance (§9.4b, §9.4e): six folded spellings sent with another parent and bill-wise flag and no opening altered the existing ledger on 2026-10-12 (§9.4d), and a spelling in another case, with another group and nothing else, on 2026-10-13 (§9.4e);
- a ledger that holds bill allocations or posted vouchers;
- the cause of the date-less `0.00`;
- the same behaviour on Gold or Education;
- `IMPORTDUPS` on a `Create` whose fields differ from the existing ledger's (both option runs
  re-sent an identical ledger);
- whether `IMPORTDUPS` changes how an opening balance is treated, which is all the reference
  scopes it to (the re-sent ledger had no opening);
- any other `IMPORTDUPS` value: neither `DupModify` nor `DupCombine` was sent (the reference
  describes `DupCombine` as combining opening balances);
- any import option other than `IMPORTDUPS`, and any formula name the reference does not document.

### 9.4h A ledger's own name can differ in case or symbols from its row's `NAME` attribute

**Measured on captured `List of Ledgers` collections, 4,017 distinct ledger GUIDs in 13 books (kept outside the repository, counted separately and not re-derived here); one row is committed.** **Confidence: PARTIAL.**

A ledger row names its ledger twice: in the row's `NAME` attribute, and as the first `NAME` under `LANGUAGENAME.LIST/NAME.LIST` (its own name; any later `NAME` is an alias). The voucher rows' `LEDGERNAME` has so far carried the attribute spelling (see the 12 Oct 2026 bullet below for a read where the two differed).

- **26** of the 4,017 GUIDs ever had an attribute that differed from their own name, in 4 of the 13 books. Every such pair shares the same letters and digits and differs in case or symbols. The committed capture `native-shape-lab-ledger-catalogue.utf16le.xml` holds one: attribute `ROUND OFF`, own name `Round Off`.
- For 21 GUIDs the attribute changed between captures (the `ALTERID` advanced) while the own name stayed the same. The own name never varied for a GUID in those captures; a `Create` in a folded spelling changed it on 12 and 13 Oct 2026 (the last bullet below, and §9.4e).
- ComplyEaze Bridge reads the own name (`standard_ledger_catalog.rs`), takes either spelling as an exact request for that one ledger in `vouchers` and the `outstandings` party detail (a spelling that is two ledgers' is `ledger_ambiguous`, and so is a case-and-spaces match over either spelling of two ledgers), and shows the own name. The voucher filter still compares the spelling the voucher rows carry. A party detail of the `outstandings` tool that finds no bill or no unallocated row for a ledger whose two spellings differ carries `report_spelling: not_established`, because the bills are matched on the voucher spelling: it may mean the report names the ledger differently, and is not a finding about the party.
- **Read on that book again, 6 Oct 2026 (PARTIAL: one book, one ledger; three read-only `vouchers` calls in a maintainers' run on a build of the stored-name change, #1085 slice a; their captures were deleted when the cycle ended, so only the committed parts below can be re-checked).** Committed: the capture `native-shape-lab-ledger-catalogue-v2.utf16le.xml` of the same synthetic book `BRIDGE SHAPE LAB` (44 ledger rows) has the Round Off row's `NAME` attribute `Round Off`, equal to its own name, where the earlier capture above has `ROUND OFF`; `vouchers-shape-lab-fy.rows.json` holds the book's 67 vouchers for its financial year, two of which carry the Round Off entry, both spelled `Round Off`. From that run, not committed: a request for `Round Off` resolved as an exact spelling and one for `ROUND OFF` as a case-and-spaces match, and both returned the same voucher (a Purchase of 21 Apr 2025) for the window the call was given, complete, without a refusal. The window of those two calls was recorded only in a note that is not committed, so which other Round Off voucher (the book holds a second) the window excluded is not shown here. So that state (attribute different from own name) was not present on the book when it was read, and which spelling a voucher row carries when the two differ was not measured then (read since: see the 12 Oct 2026 bullet below). What moved the attribute on that book is unknown; two ways the spellings come to differ have been measured since (the two bullets below).
- **Read on a book where the two spellings differed, 12 Oct 2026 (VERIFIED on one Tally and one ledger pair; the cause is INFERRED).** Evidence: branch `lab/1262-capture-answers` at `7ce2ebf5` (not for merge): 20 answers (`K1` to `K5`, requests `q1` to `q4`), `SHA256.txt`, `log.txt` and `RESULTS.md`, from TallyPrime 7.1 Silver on port 9001, by `curl` only, one request at a time, every answer HTTP 200. Two synthetic companies: `BRIDGE SPELL LAB` holds the ledger `Bridge Spell Party` and one Receipt of 1 Apr 2026 (Cash 100.00, the party 100.00); `BRIDGE SPELL TWIN` holds a ledger keyed in capitals, `BRIDGE SPELL PARTY`, and no voucher. Only `BRIDGE SPELL LAB` was read. Read by structure (`LEDGER` row attribute, first `LANGUAGENAME.LIST/NAME.LIST/NAME`, and the voucher's `LEDGERNAME` and `PARTYLEDGERNAME`):
  - **Within one load state, the voucher's ledger names equal the row's `NAME` attribute** at all five checkpoints, including the one where the attribute differed from the own name. In `K3` (restart; `TWIN` loaded first, then `LAB`) the attribute was `BRIDGE SPELL PARTY`, the own name `Bridge Spell Party`, and both voucher names `BRIDGE SPELL PARTY`. Read through `q1` and `q2`, and again through `q4` and `q3`, the two requests `ledger_movement` sends.
  - **Load order moved the attribute and the voucher's ledger names together, and not the own name.** `K4` (restart; `LAB` first, then `TWIN`) read `Bridge Spell Party` everywhere. `K3` and `K4` differ only in those name strings.
  - **Neither a second company created and loaded (`K1` against `K2`) nor a restart (`K5` against `K1`) changed any name.** `K1` and `K2` are byte-identical; `K5` is byte-identical to `K4` and differs from `K1` only in the `CMPINFO` counters, which reset after a restart.
  - **INFERRED, from one pair of load orders:** when two loaded companies share a ledger name that differs only in case, the first-loaded company's spelling is the one both the attribute and the voucher's ledger names carry.
  - So the state a stored-name filter would need (a voucher carrying the own name while the attribute differs) was not produced at any checkpoint.
- **A `Create` in a folded spelling changed the own name and left the attribute; after a restart of Tally the attribute read as the own name, 12 Oct 2026 (VERIFIED on one company on one day; the attribute was read on both sides of a restart only once, and what that shows about storage is INFERRED).** Evidence: branch `lab/masters-m1-answers` at `e783e7cb` (not for merge), the run of §9.4d's block on a ledger sent as a `Create`: one synthetic company loaded alone on licensed TallyPrime 7.1 Silver, ledger lists read by structure as above.
  - **After each of the six `Create`s in a folded spelling, the own name held the spelling sent and the attribute the earlier one.** For example attribute `MLab Case Target`, own name `MLAB CASE TARGET`. The ledger's `ALTERID` advanced with the `Create`, and the GUID did not change. For the first four ledgers every later ledger list of that run of Tally read the same pair (two to five lists each).
  - **After Tally was restarted, the four attributes equalled the own names, with no `ALTERID` change.** Tally was restarted between the run's requests of 14:27Z and 14:52Z (twice, for other work on another company, by the branch's report) and the company loaded again alone. In all 16 ledger lists read after the restart the four rows carried the new spelling in both places, with the `ALTERID` they had before it (219 to 222). No request of this run was sent in between.
  - **Two more such `Create`s after the restart read the same way** (a removed space, removed full stops): own name as sent, attribute as before, in each list to the run's last one, at 15:02Z (one to three lists). The branch's log records no restart after them.
  - **An exact-name `Create` that carried a `REMOTEID` attribute, sent to a ledger with two aliases, kept both aliases** as the second and third `NAME` of the list (the `REMOTEID` row of §9.4d; no aliased ledger was sent a `Create` without one).
  - **INFERRED, from that one restart:** the attribute a row carries after such a `Create` is held by the running Tally and not stored, so it does not survive a restart. A company shut and loaded again without a restart was not tried.
  - So an attribute that differs from the own name has two measured sources: the load order of two companies (the bullet above) and a `Create` in a folded spelling in the current run of Tally. Neither explains the change in the captured books: there the `ALTERID` advanced and the own name stayed, where a `Create` moves the own name and a load order advances no `ALTERID`.
- **Aliases as the three ledger lists return them, 30 Oct 2026 (PARTIAL: one synthetic company, one sitting).** Evidence: branch `lab/1688-ledger-aliases-answers` at `aa493681` (not for merge), sheet `lab/1688-ledger-aliases` at `33a02077`, on TallyPrime 7.2 Silver and ComplyEaze Bridge 0.7.0. The company `BRIDGE ALIAS LAB` was restored from its backup at the end, and its lists then read byte-identical to the start. Four answers are committed under `fixtures/agent/alias-lab-1688/` (their `PROVENANCE.md`).
  - **One alias, two aliases and a non-ASCII alias, keyed on Tally's ledger alteration screen, each sat in the ledger's one `LANGUAGENAME.LIST`, after the own name, in keyed order, byte for byte.** The keyed order rests on this row alone: the one ledger with two aliases has them in alphabetical order as well as keyed order, so the committed tests cannot tell keyed order from sorted order. The standard catalogue (V1), the import catalogue (V2) and the name index (V3) returned the same names. The `é` of `Lab Café Sales` arrived precomposed (U+00E9).
  - **An imported ledger `Create` whose `LANGUAGENAME.LIST` held the own name and then one alias set that alias** (`CREATED` 1). A Devanagari alias kept its exact code points. Each `Create` was sent with the envelope of the next bullet, which ComplyEaze Bridge does not send.
  - **A `Create` whose alias was another ledger's own name, exactly, answered `EXCEPTIONS` 1 with every other counter 0 and no `LINEERROR`; nothing was created or changed.** It was sent with an envelope ComplyEaze Bridge does not send (`TALLYREQUEST` Import, `TYPE` Data, `ID` All Masters), so its answer's shape is not a Bridge answer. §9.4d's `ERRORS` 1 with `Duplicate Entry!` answered the reverse case: a `Create` named as another ledger's alias.
  - **The screen capitalised each typed word of an alias,** so an all-lowercase alias could not be keyed as typed.
  - **`validate_masters` gave `alias_of` naming the right ledger for every alias,** and none for an alias typed in capitals (byte-exact only).

**Not measured:** that the first `LANGUAGENAME.LIST` is the primary language when a master has several; what the outstandings (bills) reports carry for such a ledger; a voucher carrying the own name while the attribute differs (it was reported and is not reproduced by the 12 Oct 2026 capture); whether the first-loaded company's spelling wins for other load orders, for three companies, and for differences other than case; why the second company's own Chart of Accounts showed its capitals-keyed ledger in mixed case (it was never read through a request); whether Tally accepts the attribute spelling in an import when it differs from the own name (imports are unchanged); whether an alias can equal another ledger's own name (PARTIAL, one company, 21 Oct 2026, branch `lab/1688-b1-alias` at `57806344`: on Tally's screen an alias keyed as another ledger's name in capitals, with two spaces, or equal to that ledger's exact text was refused as "Name already exists" and none was accepted; the lowercase form cannot be keyed as typed on 7.2's screen, which capitalises it (30 Oct 2026, above); by import, the exact form was refused with `EXCEPTIONS` 1 (above), and a folded form and an alias equal to another ledger's alias were not sent; the reverse, a `Create` whose name equals another ledger's alias, was refused, §9.4d); aliases in the `masters` read's rows; which spelling a voucher carries when it is imported or read between a `Create` in a folded spelling and a restart; whether the attribute follows the own name when the company is shut and loaded again without a restart.

### 9.4i A ledger `Create` on a new name moved the master mark by one and changed nothing else

**Measured 2026-10-14, licensed TallyPrime 7.1 Silver on Windows (`education_mode=false`), one synthetic company loaded alone, one ledger created, one run. Confidence: PARTIAL.** Branch `lab/ml1-live-ledger-create-answers`, `7048fecf` (not for merge). ComplyEaze Bridge sent the `Create` through its approved dispatch (pull request #1650's build at `13603dba`), after its approval dialog was answered Yes; the run's own gateway reads (`MARKS`, the ledger and group lists, and a party-fields read) were sent one at a time before and after it.

The request, as the build writes it (the run kept it by hash only), was one `LEDGER` with `ACTION="Create"`, a name that no ledger, group or alias of the company folded to, and the parent `Suspense A/c`.

- **Tally's answer, as ComplyEaze Bridge recorded it, counted the create alone** (the raw answer was kept by hash only): `CREATED` 1, and `ALTERED`, `DELETED`, `IGNORED`, `ERRORS`, `CANCELLED` and `EXCEPTIONS` 0.
- **`ALTMSTID` moved by exactly one,** from 236 to 237. It read 236 at all eight reads before the send, including those after two approval dialogs that sent nothing, and 237 at all four after. No `MARKS` answer of the company carried `ALTVCHID` (12 of 12).
- **The ledger list gained one row and changed no other:** the 19 rows before were the same by GUID and `ALTERID` after, plus one new GUID, which is the GUID ComplyEaze Bridge recorded in its verdict. The 29 group rows were the same by GUID and `ALTERID`.
- **The new ledger's party fields** read `TAXTYPE` `Others`, no `GSTDUTYHEAD`, no `PARTYGSTIN`, `OPENINGBALANCE` 0.00, and an empty registration-details list.
- **After it, nothing moved:** the master mark read 237 after a repeat call for the same batch (ComplyEaze Bridge answered from its record and sent nothing to Tally) and after a second prepare of the same name (refused by ComplyEaze Bridge before any send).

**Not established:** the dialog answered by a person's press; other ledger kinds and parents; more than one ledger in one request (three, and then ten, in one request are measured on 7.2 in §9.4k); Gold and Education; other releases; a company with Tally's security on; the dialog's own text, which was read on screen and not captured as text.

### 9.4j Each gateway master write moved the master mark by one, to the written ledger's `ALTERID`

**Measured 2026-10-12, licensed TallyPrime 7.1 Silver on Windows (`education_mode=false`), one synthetic company (`BRIDGE MASTERS LAB`) loaded alone, 21 ledger `Create` requests sent one at a time with `curl`: one series of three request lists over two sittings, Tally restarted between the first and second list. Confidence: VERIFIED for that book, release and edition; not measured elsewhere.** Branch `lab/masters-m1-answers`, `e783e7cb` (not for merge). After every write the company's marks (`ALTMSTID`) were read, and after most a ledger list with each row's `GUID` and `ALTERID`. The marks answers and four of the ledger lists are committed byte for byte under `src-tauri/crates/bridge-tally-protocol/tests/fixtures/agent/` (`masters-m1-marks/PROVENANCE.md` lists them); `agent_master_verdict_tests.rs` parses each with ComplyEaze Bridge's own parsers and checks the bullets below.

- **20 writes changed a ledger, and each moved `ALTMSTID` by exactly one,** from 216 to 236 across three request lists: eleven `Create`s of a new name (one GST duty ledger per head, six in all, a party with a GSTIN, a Suspense ledger and three other party ledgers) and nine that Tally resolved to an existing ledger and altered (§9.4d, §9.4g).
- **After each of those writes, the ledger it wrote had an `ALTERID` equal to the new `ALTMSTID`,** whether the write created the ledger or altered it. No ledger in any list read had an `ALTERID` above the mark read after the same write.
- **The one refused write moved nothing:** a `Create` whose name equalled another ledger's alias answered `ERRORS` 1, `ALTMSTID` stayed at 218, and that ledger kept its keyed `ALTERID` (211).
- **So the first master change after a recorded mark `M` gives the master it writes `ALTERID` `M`+1,** and a later change to that master moves it past `M`+1. ComplyEaze Bridge relies on this in two places, `M` being the mark it read last before the send (`FirstChangeAfterIntent` in `agent_master_verdict.rs`). Where Tally's answer to a ledger `Create` was lost, a later read that finds the ledger as sent at `M`+1 settles the create as `posted_unattributed`, never verified. Where the answer is on file, a later read verifies a create only if the ledger is at `M`+1; straight after the send, the mark must have stepped by exactly one (ADR 0004, 10 Oct 2026 amendment, condition 3).

**Not measured:** an answer lost on its way back; a create Tally ran after the client stopped waiting; a master keyed on Tally's screen (whether it moves the mark the same way); a `Create` of an existing ledger identical in every field (whether a change that alters nothing moves the mark); groups and other master types; two writes at once from different clients; Gold, Education and other releases.

### 9.4k Three ledger `Create`s in one request: one create counted for each, the mark stepped by three, in request order

**Measured 2026-10-29, licensed TallyPrime 7.2 Silver on Windows, one synthetic company (`BRIDGE LEDGERBOX CI LAB`) loaded alone, no vouchers, two import requests sent with `curl`, once. Confidence: PARTIAL (one sitting, one book).** Sheet `lab/690-batch-ledger-create-l0` at `83a5c989`; answers `lab/690-batch-ledger-create-l0-answers` at `078db03e` (not for merge), each answer kept byte for byte with its sha256. Each request was one `Import Data` envelope (`REPORTNAME` `All Masters`) holding three `LEDGER` messages with `ACTION="Create"`, rendered by ComplyEaze Bridge's own ledger `Create` message and import envelope: parties under Sundry Creditors, not bill-wise, no opening, no GSTIN. Before and after each request the company's marks, the V3 ledger catalogue and the group snapshot were read. The company was backed up before the first request and restored after; the marks and the ledger catalogue then read back byte-identical to the first read.

- **Three new names in one request counted `CREATED` 3**, and `ALTERED`, `DELETED`, `COMBINED`, `IGNORED`, `ERRORS`, `CANCELLED` and `EXCEPTIONS` 0, with no `LINEERROR`.
- **`ALTMSTID` stepped by exactly three** (208 to 211), and the three new ledgers took `ALTERID`s 209, 210 and 211 **in request order**. Every ledger and group read before kept its GUID and `ALTERID`.
- **One name already a ledger, in a request of three, was altered in place and the other two were created:** `CREATED` 2, `ALTERED` 1, every other counter 0, no `LINEERROR`. The existing ledger was sent with the fields it already had. It kept its GUID, and its `ALTERID` still moved (210 to 213).
- **The mark stepped by three for that request too** (211 to 214). Each master the request wrote, the altered one included, took the mark's next value in request order: 212, 213 (the altered ledger) and 214.
- **So a write into an existing ledger inside a batch does not change the step:** it shows only as `ALTERED` and in a read-back of the masters that existed before. It answers one item of §9.4j's not-measured list for this book and release: an alteration that changed no field moved the ledger's `ALTERID` and the mark.

**Ten new names in one request (L0b, measured 2026-10-29 on the same company, release and edition, one request sent with `curl`, once; PARTIAL):** sheet `lab/690-batch-ledger-create-l0b` at `754d7c5e`; answers `lab/690-batch-ledger-create-l0b-answers` at `5efb36d4` (not for merge). The request held ten `LEDGER` messages of the same shape. It counted `CREATED` 10 and every other counter 0, with no `LINEERROR`; `ALTMSTID` stepped by exactly ten (208 to 218); the ten new ledgers took `ALTERID`s 209 to 218 in request order; and every ledger and group read before kept its GUID and `ALTERID`. The company was backed up before the request and restored after, and then read back byte-identical to the first read.

ComplyEaze Bridge sends up to ten ledgers of one parent in one approved request (#2181, part of #690), resting on these two measurements. It verifies a batch only with one create counted per ledger, a mark step of exactly the batch's size straight after the send, and, on a later read, the ledgers' `ALTERID`s being `M`+1 to `M`+N. It compares them as a set, not in request order, until a repeat of these sittings measures the order again (ADR 0004, amendment of 31 Oct 2026).

**Not measured:** a request of more than ten ledgers; ledgers of other kinds and parents in one request; a request carrying an alias or a fold of an existing name; Gold, Education and other releases; a repeat of either sitting.
