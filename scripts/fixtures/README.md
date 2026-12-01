# Parser fixtures

`*-bbox-capture.xml` are `pdftotext -bbox-layout` output from **real** bank statements, sanitised.
Every coordinate, word break, line break and entity encoding is the PDF producer's; every customer
value is fabricated. They are the only fixtures in this repository that can catch a change in a
bank's statement template or in poppler's serialisation, because they are the only ones this
repository did not write.

Read the banner comment at the top of each file for exactly what is real and what is not.

`source-draft-capture-bindings.json` is not a bank capture. It is a
`SourceDraftCatalogTargets` payload: its `targets` are the ledger names the production reader
parses from the captured, synthetic-company catalogue
`src-tauri/crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue.utf16le.xml`
(see that capture's `.json` sidecar), its `bindings` come from running authored source XML through
the production binder, and its `evidence` digests are copied from the sidecar. Its own `provenance`
object says the same. `src-tauri/src/source_draft/catalog_tests.rs` asserts that `targets`,
`bindings` and `evidence` still equal the live producer's output; `scripts/source-draft-screen.test.tsx`
serves it as a mocked backend response. No capture byte count or SHA-256 is declared for it; its
integrity digest, at the end, pins the committed bytes only.

## How they were made

They were made once from two real statements by a sanitiser script, which has been removed with the
Python bank-statement tool (#1748): a capture is not re-derived, and not remade. The sanitiser
kept every coordinate, word break, line break and entity encoding of the PDF producer's output, and
replaced every customer value with a fabricated one; the banner comment of each file says what is
real and what is not. What now pins them are the byte counts and SHA-256 digests below.

## Byte integrity

`scripts/fixtures/**` is `-text` in `.gitattributes` and the directory is registered in
`scripts/fixture-roots.mjs`. Line-ending normalisation would rewrite the geometry these fixtures
exist to preserve.
A capture for a new bank is not added (see the next section).

## No new real captures

The two bank captures above are the last of their kind. A statement's text layer places every
word, and the width and position of a word that has been masked can still identify it, so a
sanitised `pdftotext -bbox-layout` capture is not committed for a new bank or a new layout: the
Union Bank and Bank of Baroda layouts were added from shapes measured on statements that stay
private, and `src-tauri/crates/bridge-bank-statement/examples/layout_probe.rs` prints no position of
a masked word on its line. A future public fixture from a real statement needs a design that follows that
contract, written when it is needed; until then none is added. A person reviews any capture that
is. `src-tauri/crates/bridge-bank-statement/tests/committed_captures_tests.rs` is only a tripwire
over `*-bbox-capture.xml` here: it fails on a character outside ASCII in the text, once the XML's
entities are decoded and the XML comments (the banner) are set aside, and it would pass on the raw text layer
of an English statement.

## cargo-audit reports

`cargo-audit-report-0459-*.json` are the unedited stdout of `cargo audit --file src-tauri/Cargo.lock --json`
(cargo-audit 0.22.2, the version `.github/workflows/dependency-security-scheduled.yml` pins), run on
2026-11-09 against the advisory database as fetched that day, from a folder holding only
`src-tauri/Cargo.lock` and `.cargo/audit.toml`. Both used the lockfile of master at `ae38a75c`.
`-reported` used master's `.cargo/audit.toml` (ten ignored ids; RUSTSEC-2026-0459 is reported as a
vulnerability). `-accepted` used the file of #2435's head `b2f6497a` (eleven ignored ids; nothing
reported). `scripts/audit-tracking-issue.test.mjs` reads them for what the report's `settings.ignore`
holds. They hold no customer data: crate names, versions and public advisory text only.

`cargo-audit-config-0459-accepted.toml` is not a capture. It is `.cargo/audit.toml` as it stood at
`6439ea09`, copied byte for byte from git: its ignore list is the same eleven ids as `b2f6497a`'s, the
file `-accepted` was run beside. The real file dropped RUSTSEC-2026-0459 in #2573, so the tests pair
`-accepted` with this copy. `-reported` is read for its ten ids and its reported RUSTSEC-2026-0459.

`cargo-audit-report-unic-retired.json` is the unedited stdout of the same command and cargo-audit version,
run on 2026-12-01 against the advisory database as fetched that day (commit `de4a3c7e`), from a folder
holding only master's `src-tauri/Cargo.lock` at `222ae7f9` and `.cargo/audit.toml` with the five unic
entries (RUSTSEC-2025-0075, -0080, -0081, -0098, -0100) removed. No `unic-` package was left in that
lockfile, and the database held all five advisories, yet the report names none of them: the five ignored
nothing. It holds the real file's five ids, and the tests pair it with the real file.

When an entry in `.cargo/audit.toml` is added, renewed or removed, two test files read the real file and
can change with it. `scripts/audit-review-by.test.mjs` reads every `Review-by` date: it fails once one
has passed, and expects at least three. `scripts/audit-tracking-issue.test.mjs` holds the real file's ids
equal to the `settings.ignore` of `-unic-retired`, expects a date on every entry, and counts the three
`zbus` ids that share one comment block. It also writes out the review date of that block, so a
renewal changes that line. A changed id list therefore needs a new capture to pair
with the real file, taken as described above, or the pairing changed as #2573 changed it. A test that
fails after such an edit is updated to say what the file now holds. It is never loosened to get a green
run.

## Integrity digests

Each row is the SHA-256 of the file's committed bytes, which
`scripts/check-fixture-provenance.mjs` checks (#838). A digest pins the bytes as
committed and claims nothing about where they came from: the Capture column
repeats only what this note says above.

| Fixture | Bytes | SHA-256 (integrity digest) | Capture |
| --- | ---: | --- | --- |
| `hdfc-bbox-capture.xml` | 34,113 | `ff01bde0f4330141907f2d6e9eeba8e2cf49c77c53437f3f8cdb10fc374bb6e2` | sanitised from a real statement, as above |
| `sbi-bbox-capture.xml` | 21,091 | `615280486efa461bb15a4d0d4103fc66ea9706799171966cf739bd1447828916` | sanitised from a real statement, as above |
| `source-draft-capture-bindings.json` | 1,936 | `8e7b43f90a93086ece50c270b9747c83ba473ee1fc4246c8d23cf160592dfe2e` | not a capture, as above |
| `cargo-audit-report-0459-accepted.json` | 1,538 | `5906d9e201595bbf27606a0c1fa54fc1fcdcb165391b13ec1e749833ead20028` | captured, byte-exact: cargo-audit 0.22.2 output, see below |
| `cargo-audit-report-0459-reported.json` | 4,533 | `ac589a231229de06bbb7518c7b67daccc6ee205bde75e25d152d3163c8e34f8c` | captured, byte-exact: cargo-audit 0.22.2 output, see below |
| `cargo-audit-report-unic-retired.json` | 1,999 | `887b961ac1be1abca75dbb136a4fc19f7160a933882e82bae8aeddf7e96e38a1` | captured, byte-exact: cargo-audit 0.22.2 output, see below |
| `cargo-audit-config-0459-accepted.toml` | 10,676 | `b01c72173238ea3e9a30546e9d4afc0ae6b8c671cfdaa37185169a5e2ef4aa5a` | not a capture: a copy from git of `.cargo/audit.toml` at `6439ea09`, see above |
