# Review checklist

Link at least one completed checklist item in every pull request. Check every
item relevant to the change and mark non-applicable sections explicitly.

## Functional checks

- [ ] Repository identity and command entry points remain `bridge`-scoped.
- [ ] New or changed Tally calls use the serial queue path.
- [ ] Errors are actionable without exposing sensitive values.
- [ ] Database changes include migration compatibility and rollback notes.
- [ ] New or changed commands validate inputs and surface user-safe errors.
- [ ] The change adds no network destination other than the local Tally, and the
  egress gate (`scripts/check-tally-egress-boundary.mjs`) stays green.

## Privacy and security checks

- [ ] No secrets, credentials, certificate data, personal data, customer data,
  local usernames, or absolute machine paths appear in source, fixtures, logs,
  screenshots, documentation, or Git metadata intended for publication.
- [ ] Potential vulnerabilities remain in the private advisory flow until
  coordinated disclosure is safe.
- [ ] Endpoints and command handlers enforce explicit input validation.
- [ ] File and library paths are repository-relative, app-data-relative, or
  user-selected; no path assumes a developer machine or operating system.
- [ ] Security-sensitive changes include a security-focused reviewer sign-off.
- [ ] Tally, credential, endpoint, and document changes include explicit
  security impact notes.

## Cross-platform checks

- [ ] Shared build and check commands pass without shell-specific syntax.
- [ ] Platform-specific behavior uses supported OS APIs and portable path joins.
- [ ] Native Windows validation evidence is attached when affected.
- [ ] Native macOS validation evidence is attached when affected.
- [ ] Missing platform evidence is documented as a release blocker or known gap.

## Packaging and release checks

- [ ] Changed entry points are covered by build and packaging commands.
- [ ] Frontend, backend, binary, bundle, and product names are consistent.
- [ ] Package, Cargo, Tauri, changelog, and tag versions identify one licensing
  and release boundary.
- [ ] CI is updated when commands, supported hosts, or publish logic change.
- [ ] Locked production dependencies pass the frontend registry and RustSec
  advisory audits.
- [ ] Existing workflow changes include rollback and migration compatibility.
- [ ] Repository setup changes update
  [docs/bootstrap/managed-git.md](./docs/bootstrap/managed-git.md).
- [ ] Project manifests, LICENSE, README, and NOTICE use consistent licensing
  metadata, and required third-party attributions are preserved.
- [ ] Supported installers contain LICENSE, NOTICE, and the generated locked
  third-party license reports.
- [ ] New code/assets have a source, rights, license, and attribution record in
  `docs/provenance.md` or `NOTICE`.

## Mutation checks

- [ ] A change to a Rust source file under `src-tauri/src/` that
  `scripts/review-tier-paths.json` classes `write-path` runs
  `cargo mutants --in-diff` with the diff of that file (for example from
  `git diff`) and states the result in the pull request body: the mutants
  caught and missed, and each missed one killed by a test or kept with its
  reason. A change with nothing there to mutate, such as one to tests only,
  says so instead. The records under `src-tauri/tests/mutations/` show the form.
