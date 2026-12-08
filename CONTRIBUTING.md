# Bridge contributor guide

## Code of conduct

Follow [CODE_OF_CONDUCT.md](./CODE_OF_CONDUCT.md). Keep discussions
constructive, technical, and free of private customer or contributor data.

## Contribution license

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in Bridge is provided under the Apache License,
Version 2.0, without additional terms or conditions. Mark material that is
not a contribution conspicuously as `Not a Contribution`.

The logo and icon files listed in [NOTICE](./NOTICE) are not licensed under
Apache-2.0: all rights in them are reserved (see [TRADEMARKS.md](./TRADEMARKS.md)).

Only submit work that you have the right to license. Identify third-party
material in the pull request and preserve all applicable copyright,
attribution, and license notices. Update [NOTICE](./NOTICE) when a required
attribution is introduced.

## Development setup

The repository is
self-contained: build and development commands resolve files relative to the
clone, not to a developer-specific directory. It holds a Tauri desktop
application and the MCPB packaging path for Claude Desktop, with
React/TypeScript and Rust components for Tally and local database
operations.

Use the [supported development hosts](#supported-development-hosts) and
[contributor quick start](#contributor-quick-start) below.
That is the canonical prerequisite and command list; it covers the native
Tauri, Perl/SQLCipher, and LLVM/libclang requirements. After setup, run the
smallest relevant check for the files you changed, then the applicable final-candidate checks in [Bridge CI](./.github/workflows/ci.yml).
Common application checks are:

```text
corepack pnpm test
corepack pnpm run cargo:test
corepack pnpm run build
corepack pnpm run cargo:check
```

CI includes additional formatting, lint and boundary gates; use the workflow as
the complete command reference.

Run `corepack pnpm run tauri:build` on each native target host when validating
packaging. Do not treat a Windows build as macOS evidence or the reverse.

### Supported development hosts

Bridge is intended to build and run on Windows and macOS 12.4 or later. Run
platform checks on a native host for each operating system; a successful build
on one operating system does not verify the other.

Shared prerequisites:

- Node.js 24 (>=24.15.0) and Corepack (`.node-version` pins the CI baseline)
- the Rust toolchain pinned by `rust-toolchain.toml`
- Perl 5 with `Locale::Maketext::Simple` for the bundled SQLCipher/OpenSSL build
- LLVM/libclang for SQLCipher binding generation (`LIBCLANG_PATH` may be required)
- the operating-system dependencies listed in the
  [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

On Windows, install the Microsoft C++ build tools, WebView2 components, and a
complete Perl distribution such as Strawberry Perl. If another incomplete
`perl.exe` appears first on `PATH`, set `OPENSSL_SRC_PERL` to the complete Perl
executable. Install LLVM as well; if `libclang.dll` is not discoverable, set
`LIBCLANG_PATH` to its directory (commonly `C:\Program Files\LLVM\bin`). On
macOS, install Xcode Command Line Tools. Bridge's macOS bundles require macOS
12.4 or later.

### Contributor quick start

Run these commands from the repository root in PowerShell, Command Prompt, or a
POSIX-compatible shell:

```text
corepack pnpm install --frozen-lockfile
corepack pnpm exec playwright install chromium webkit
corepack pnpm test
corepack pnpm run build
corepack pnpm run cargo:check
corepack pnpm run tauri:dev
```

`pnpm test` includes Chromium and WebKit evidence-drawer focus suites; installing
the lock-pinned browsers after dependencies is therefore required once for each
developer environment. `tauri:dev` starts the Vite development server and
desktop application. It does not require a fixed checkout location. The first
Rust build can take several minutes.

For a release build, run `corepack pnpm run tauri:build` on each target host.
CI-produced bundles are unsigned smoke artifacts only. Do not redistribute a
desktop installer until the signing, notarization, provenance, and rollback
gates in [the release runbook](./docs/release-process.md) are complete.

### Platform verification

Before claiming support for a platform, run the following on that platform:

```text
corepack pnpm install --frozen-lockfile
corepack pnpm run build
corepack pnpm run cargo:check
corepack pnpm run tauri:build
```

Also manually exercise the affected Tally workflows.
Vendor integrations may require host-specific software even though repository
paths and project commands are portable.

### The desktop app

**The extension is built from the same source library as the desktop app.**
Packages up to 0.3.0 contained an unfinished document-upload feature and an
AXAL sign-in, which no tool of the extension reached. That code was removed
([#914](https://github.com/ComplyEaze/bridge/pull/914)) and releases from 0.4.0 on do
not contain it; the only network client in ComplyEaze Bridge's own code
connects to Tally on your own computer. No desktop installer is published.
See [Security and privacy](./docs/security-and-privacy.md).

The Bridge **desktop application** is a separate program and has no published
installer; building it from source is described under *Contributor quick start*
above.

The desktop also offers [local XML draft preparation](./docs/source-drafts.md) through **Prepare file**. It preserves source observations beside editable proposals and saves a local draft for later review.

### Integration trust boundaries

Bridge restricts native network and file access even if the renderer is
compromised:

- Tally connections are loopback-only (`localhost`, `127.0.0.0/8`, or `::1`).
  Remote plaintext Tally hosts are intentionally rejected.
- Showing an export in the file manager accepts only a file ComplyEaze Bridge
  exported since it started; any other path the renderer sends is refused
  before anything is launched.

### Privacy and safe diagnostics

Do not commit or attach real customer, company, tax, certificate, credential,
financial, or document data. Before sharing logs, screenshots, fixtures, or
reproduction steps, replace personal and customer data with synthetic values
and remove local usernames and absolute paths. See [SECURITY.md](./SECURITY.md)
for private reporting and handling requirements.

### Repository map

- `src/` - React UI and API bindings
- `src-tauri/` - Rust core and Tauri configuration
- `docs/` - architecture, roadmap, and operational guidance
- `.github/` - issue and pull-request templates plus CI configuration

### Governance

- [Agent responsibilities](./AGENTS.md)
- [Review checklist](./review-checklist.md)
- [Security policy](./SECURITY.md)
- [Rectification guidelines](./docs/rectify-guidelines.md)
- [Roadmap](./docs/step-by-step-roadmap.md)
- [Managed Git guidance](./docs/bootstrap/managed-git.md)
- [Source and asset provenance](./docs/provenance.md)
- [Release process](./docs/release-process.md)

## Before you push

These checks catch the commonest CI failures in seconds, where a failed CI run
costs a full cycle. Run them from the repository root, in this order. The times
are rounded and were measured on one machine (macOS, Node 24.21.0, cargo 1.96.0):

```text
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check   # about 4 s
node scripts/check-unbounded-reads.mjs                            # about 1 s
node scripts/check-conflict-markers.mjs                           # about 1 s
node scripts/check-ci-workflow-consistency.mjs                    # about 1 s
node scripts/check-surface-ack.mjs --mode pull_request --pr <N> --base origin/master  # under 1 s
```

The fourth runs `cargo metadata --no-deps`, not a build, and fetches no crates.
The fifth needs the pull request's number, so run it once the PR is open. It
reads commits, not the working tree, so commit your changes and the
acknowledgement file first. The file is named for the PR number
(`docs/tally/compatibility/acks/pr-<N>.txt`), and a pinned-path change needs it.
The local run approximates CI, which stays the authority.

## Branching

- Use short-lived branches from `master`.
- Use `feat/` for features, `fix/` for defects, `refactor/` for refactors,
  `chore/` for infrastructure or docs, and `rectify/` for regressions.
- Use an imperative commit subject no longer than 72 characters.

All changes go through a pull request. Follow
[docs/rectify-guidelines.md](./docs/rectify-guidelines.md) for regressions.
Potential vulnerabilities and credential/data leaks must use the private flow
in [SECURITY.md](./SECURITY.md); do not open a public issue or PR until
coordinated disclosure is safe.

## Pull-request requirements

Use the [pull-request template](./.github/PULL_REQUEST_TEMPLATE.md). It asks
for one concrete outcome, scope and reuse/deletion decisions, exact candidate
evidence, compatibility and rollback notes, and the required security and
platform details. Every pull request must link at least one completed item in
the [review checklist](./review-checklist.md).

A change a user or an integrator can see adds its entry to the change list as a new
file, `docs/changelog/unreleased/<added|changed|removed>/<issue number>-<words-with-hyphens>.md`,
holding one bullet that cites the issue; it does not edit `CHANGELOG.md`, which
every other pull request would also edit. The format is in
[docs/release-process.md](./docs/release-process.md), under `CHANGELOG.md`.

Never paste raw production logs. Redact or replace names, email addresses,
company and tax identifiers, financial data, document contents, certificate
details, PINs, tokens, usernames, and absolute local paths.

## Issue and triage requirements

- Use the bug or feature template in `.github/ISSUE_TEMPLATE`.
- Assign exactly one area label: `area:tally`, `area:tax-audit`,
  `area:infra`, or `area:security`.
- Assign a severity label for bugs: `severity:p1` through `severity:p4`.
- Use `type:rectify` for a regression introduced by a merged change and link
  the introducing pull request.
- Include the operating system and Bridge version for workflow bugs. Add Tally
  vendor versions only when relevant and safe to disclose.

Use synthetic reproduction data. Do not attach customer files, certificate
output, secrets, or machine-specific paths.
