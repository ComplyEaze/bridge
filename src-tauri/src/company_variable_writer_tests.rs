//! The company variable has one writer (#2397, IMPLEMENTATION_GUIDE §8, rule I2).
//!
//! `ValidatedCompanyName::xml_static_variables` in the protocol crate renders the
//! `STATICVARIABLES` block and its `SVCURRENTCOMPANY`, and every builder hands it a validated
//! name: the unvalidated seam that once stood beside it is gone (#2397). These scans hold that in
//! place: no other production file writes either, and each file calls the writer exactly as often
//! as its pinned count, so a new call of the writer fails until it is counted. A new entry point that reaches an
//! existing call through a shared core adds no call and is not caught here.
//!
//! Both scans read the production sources that `hand_entry_texts_tests` reads (`src` and each
//! `crates/*/src`), and also `build.rs`, `examples` and each `crates/*/examples` and
//! `crates/*/benches`. They leave out `*tests.rs` files, `tests` directories and the body of
//! every inline `#[cfg(test)] mod name { … }`. Comments are never read. The call count reads code
//! with every comment and literal blanked; the writer scan reads string literals only.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::hand_entry_texts_tests::{lex, production_part, production_sources, scan};

/// The one file allowed to write the block.
const WRITER: &str = "crates/bridge-tally-protocol/src/xml_read_profiles.rs";

/// The string literals of [`WRITER`] that open the block, exactly: the private writer's template
/// and the company-list template, which names no company.
const WRITER_LITERALS: usize = 2;

/// The request-byte tables. Every builder whose request reaches the writer is meant to have a row
/// in one of them, or to be listed in [`NOT_PINNED`]; review keeps that, not a test.
const TABLES: [&str; 2] = [
    "crates/bridge-tally-protocol/src/request_bytes_tests.rs",
    "src/agent_import_request_bytes_tests.rs",
];

/// Builders whose request reaches the writer, directly or through a shared envelope, and that
/// have no row in [`TABLES`], with their file and why. The test checks only that each one is
/// defined where listed and has no row.
const NOT_PINNED: &[(&str, &str, &str)] = &[(
    "render_voucher_batch_xml",
    "src/agent_lab_import.rs",
    "it mints a fresh UUID for each voucher, so its bytes differ on every call",
)];

/// The production calls of the writer each file holds, exactly: calls of
/// `xml_static_variables` and of the private `static_variables`. In [`WRITER`] the last includes
/// the call through which the typed method reaches it.
const WRITER_CALLS: &[(&str, usize)] = &[
    ("crates/bridge-tally-protocol/src/import_envelope.rs", 1),
    ("crates/bridge-tally-protocol/src/ledger_census.rs", 2),
    (
        "crates/bridge-tally-protocol/src/native_company_features.rs",
        1,
    ),
    ("crates/bridge-tally-protocol/src/native_masters.rs", 2),
    (
        "crates/bridge-tally-protocol/src/native_outstandings/party_bills.rs",
        1,
    ),
    (
        "crates/bridge-tally-protocol/src/native_outstandings/request.rs",
        8,
    ),
    (
        "crates/bridge-tally-protocol/src/native_statement_reports.rs",
        1,
    ),
    (
        "crates/bridge-tally-protocol/src/native_stock_summary.rs",
        1,
    ),
    (
        "crates/bridge-tally-protocol/src/native_trial_balance/mod.rs",
        1,
    ),
    ("crates/bridge-tally-protocol/src/outstandings_shared.rs", 1),
    ("crates/bridge-tally-protocol/src/xml_read_profiles.rs", 6),
    ("src/agent_import.rs", 1),
    ("src/agent_import_invoice_wire.rs", 7),
    ("src/agent_lab.rs", 2),
    ("src/agent_lab_import.rs", 2),
    ("src/agent_read_profiles.rs", 4),
];

/// Production files whose string literals name the variable without writing a request, with
/// the most such literals each may hold and why.
const NAMED_NOT_WRITTEN: &[(&str, usize, &str)] = &[
    (
        "src/agent_import.rs",
        1,
        "the import tool's description names the variable in its warning",
    ),
    (
        "src/tally/runtime.rs",
        2,
        "request_scopes_company reads the variable a finished request names",
    ),
];

/// The identifier tokens of blanked `code`.
fn tokens(code: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = None;
    for (at, ch) in code.char_indices() {
        let word = ch.is_ascii_alphanumeric() || ch == '_';
        match (word, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                tokens.push(&code[from..at]);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        tokens.push(&code[from..]);
    }
    tokens
}

/// Calls of the writer in blanked `code`: each `xml_static_variables` not after `fn`, and each
/// `static_variables` followed by `(` and not after `fn`. A local of that name is not a call;
/// the private writer passed as a function value is not counted either, and only its own file
/// could do that.
fn writer_calls(code: &str) -> usize {
    let mut words: Vec<(&str, usize)> = Vec::new();
    let mut start = None;
    for (at, ch) in code.char_indices().chain([(code.len(), ' ')]) {
        match (ch.is_ascii_alphanumeric() || ch == '_', start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                words.push((&code[from..at], at));
                start = None;
            }
            _ => {}
        }
    }
    words
        .iter()
        .enumerate()
        .filter(|(at, (word, end))| {
            let after_fn = *at > 0 && words[at - 1].0 == "fn";
            let called = code[*end..].trim_start().starts_with('(');
            !after_fn
                && (*word == "xml_static_variables" || (*word == "static_variables" && called))
        })
        .count()
}

/// How many string literals of `source` name the variable or open the block: `<SVCURRENTCOMPANY`
/// or `<STATICVARIABLES` in any case, or `SVCURRENTCOMPANY` as spelt. A TDL formula's
/// `##SVCurrentCompany` reads the variable and is not counted.
fn writer_hits(source: &str) -> usize {
    lex(&production_part(source))
        .1
        .iter()
        .filter(|literal| {
            let lower = literal.to_ascii_lowercase();
            lower.contains("<svcurrentcompany")
                || lower.contains("<staticvariables")
                || literal.contains("SVCURRENTCOMPANY")
        })
        .count()
}

fn blanked(source: &str) -> String {
    lex(&production_part(source)).0
}

/// The files both scans read: [`production_sources`], then `build.rs`, `examples`, and each
/// `crates/*/examples` and `crates/*/benches` that exists, under the same exclusions.
fn sources() -> BTreeMap<String, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = production_sources();
    let build = fs::read_to_string(root.join("build.rs")).expect("build.rs is readable");
    sources.insert("build.rs".to_string(), build);
    scan(&root.join("examples"), "examples", &mut sources);
    let mut crates: Vec<_> = fs::read_dir(root.join("crates"))
        .expect("the crates directory is readable")
        .flatten()
        .collect();
    crates.sort_by_key(|entry| entry.file_name());
    for krate in crates {
        let name = krate.file_name().to_string_lossy().into_owned();
        for directory in ["examples", "benches"] {
            scan(
                &krate.path().join(directory),
                &format!("crates/{name}/{directory}"),
                &mut sources,
            );
        }
    }
    sources
}

/// What a scan over `sources` must have read before "nothing found" means anything: at least 100
/// files, the writer, `build.rs` and one example among them.
fn unread(sources: &BTreeMap<String, String>) -> Option<String> {
    let examples = sources
        .keys()
        .filter(|path| path.contains("examples/"))
        .count();
    (sources.len() < 100
        || !sources.contains_key(WRITER)
        || !sources.contains_key("build.rs")
        || examples == 0)
        .then(|| {
            format!(
                "the scan read {} files and {examples} example(s); it must read at least 100, the \
                 writer, build.rs and the examples among them",
                sources.len()
            )
        })
}

#[test]
fn the_scans_count_what_they_say() {
    let calls = |code: &str| writer_calls(&blanked(code));
    assert_eq!(
        calls("fn f(c: &C) -> String { c.xml_static_variables(\"\", \"\") }"),
        1
    );
    assert_eq!(
        calls(
            "fn f() { let static_variables = c.xml_static_variables(a, b); g(&static_variables) }"
        ),
        1,
        "a local named like the private writer is not a call"
    );
    assert_eq!(
        calls(
            "fn static_variables(a: &str) -> String { a.into() }\nfn f() { static_variables(a) }"
        ),
        1,
        "a definition is not a call"
    );
    assert_eq!(
        calls("pub fn xml_static_variables(&self) -> String { super::static_variables(a, b, c) }"),
        1
    );
    assert_eq!(
        calls("// c.xml_static_variables(a, b)\nconst A: &str = \"static_variables(\";"),
        0,
        "comments and literals are not code"
    );

    assert_eq!(
        writer_hits("const A: &str = \"<STATICVARIABLES><SVCURRENTCOMPANY>\";"),
        1
    );
    assert_eq!(
        writer_hits("const A: &str = r#\"<svCurrentCompany>{}\"#;"),
        1
    );
    assert_eq!(writer_hits("const A: &[u8] = b\"SVCURRENTCOMPANY\";"), 1);
    assert_eq!(
        writer_hits("const A: &str = \"<COMPUTE>X:$GUID:Company:##SVCurrentCompany</COMPUTE>\";"),
        0,
        "a TDL formula reading the variable writes nothing"
    );
    assert_eq!(
        writer_hits("/// <STATICVARIABLES> SVCURRENTCOMPANY\n// SVCURRENTCOMPANY\nfn f() {}"),
        0,
        "comments are not read"
    );
}

#[test]
fn no_production_file_but_the_writer_writes_the_company_variable() {
    let sources = sources();
    let allowed: BTreeMap<&str, usize> = NAMED_NOT_WRITTEN
        .iter()
        .map(|(path, most, _)| (*path, *most))
        .collect();
    let mut problems: Vec<String> = unread(&sources).into_iter().collect();
    match sources.get(WRITER) {
        Some(writer) if writer_hits(writer) == WRITER_LITERALS => {}
        Some(writer) => problems.push(format!(
            "{WRITER}: {} literal(s) open the block, exactly {WRITER_LITERALS} expected: a new \
             template there needs a row in the request-byte tables {TABLES:?}",
            writer_hits(writer)
        )),
        None => problems.push(format!("{WRITER}: not read, so the scan proves nothing")),
    }
    for path in allowed.keys() {
        if !sources.contains_key(*path) {
            problems.push(format!(
                "{path}: allowed but not read (moved, or the tree is unreadable)"
            ));
        }
    }
    for (path, source) in &sources {
        if path == WRITER {
            continue;
        }
        let hits = writer_hits(source);
        match allowed.get(path.as_str()) {
            _ if hits == 0 => {}
            Some(most) if hits <= *most => {}
            Some(most) => problems.push(format!("{path}: {hits} literal(s), at most {most}")),
            None => problems.push(format!("{path}: {hits} literal(s), none allowed")),
        }
    }
    assert!(
        problems.is_empty(),
        "Only {WRITER} writes STATICVARIABLES and SVCURRENTCOMPANY: render the block with \
         `ValidatedCompanyName::xml_static_variables` (#2397).\n{}",
        problems.join("\n")
    );
}

#[test]
fn each_file_calls_the_writer_as_often_as_pinned() {
    let sources = sources();
    if let Some(problem) = unread(&sources) {
        panic!("{problem}");
    }
    let blanked: BTreeMap<&str, String> = sources
        .iter()
        .map(|(path, source)| (path.as_str(), blanked(source)))
        .collect();
    let found: BTreeMap<&str, usize> = blanked
        .iter()
        .map(|(path, code)| (*path, writer_calls(code)))
        .filter(|(_, calls)| *calls > 0)
        .collect();
    let pinned: BTreeMap<&str, usize> = WRITER_CALLS.iter().copied().collect();
    assert_eq!(
        pinned.len(),
        WRITER_CALLS.len(),
        "WRITER_CALLS names a file twice"
    );
    assert!(
        found.values().sum::<usize>() > 0,
        "no call of the writer found, so the scan proves nothing"
    );
    if found != pinned {
        let table: String = found
            .iter()
            .map(|(path, calls)| format!("    ({path:?}, {calls}),\n"))
            .collect();
        panic!(
            "the production calls of the company-variable writer changed (#2397). Give each new \
             builder a row in one of {TABLES:?}, or list it in NOT_PINNED with its reason, then \
             set WRITER_CALLS to the calls found now:\n{table}"
        );
    }
}

#[test]
fn each_unpinned_builder_is_defined_where_listed_and_has_no_row() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let sources = sources();
    let tables: Vec<(&str, String)> = TABLES
        .iter()
        .map(|path| {
            let table = fs::read_to_string(root.join(path))
                .unwrap_or_else(|error| panic!("{path} is unreadable: {error}"));
            assert!(
                table.contains("const TABLE: &[(&str, &str)]"),
                "{path}: no table found"
            );
            (*path, table)
        })
        .collect();
    for (builder, path, _) in NOT_PINNED {
        let code = blanked(
            sources
                .get(*path)
                .unwrap_or_else(|| panic!("{path} is not read")),
        );
        assert!(
            tokens(&code)
                .windows(2)
                .any(|window| window == ["fn", *builder]),
            "{path} defines no `{builder}`: update NOT_PINNED"
        );
        for (table_path, table) in &tables {
            assert!(
                !table.contains(&format!("\"{builder}")),
                "`{builder}` has a row in {table_path}: remove it from NOT_PINNED"
            );
        }
    }
}
