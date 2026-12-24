//! #1942: a failure code can reach the egress receipt, so each one should be a declared variant
//! (`agent_failure_code.rs`), never a string a site writes. Sites not yet converted are counted
//! here per production file: a snake_case literal, alone or with any text after its colon
//! (`argument_invalid:kind`), made into a `String` (`.to_string()`,
//! `.to_owned()`, `.into()`, `String::from(..)`, `ToolFailure::from(..)`), or a code built by
//! `format!` with a name after its colon. Each file's pin is an upper bound that may only be
//! lowered, unless this scan is widened and counts sites it did not see before; a converted site
//! lowers its file's pin. Test modules (an inline `#[cfg(test)] mod name {`
//! through its closing brace, and `*tests.rs`) never count; code after such a module does.
//!
//! Not counted yet, so not held by this test: a code kept in a `const NAME: &str` and made into a
//! `String` where the name is used, a code chosen by a `match` whose result is made into a
//! `String` after the match, and a code built by `format!` with its name before an underscore
//! (`"{key}_invalid"`). The steps of #1942 that convert those sites remove them without a count;
//! the last step deletes `From<String>` for `ToolFailure` and the receipt's string checks.
//!
//! A second table, [`STRING_ERRORS_PINNED`], counts per production file what still keeps a code a
//! `String` once a site is typed: each return type written `-> Result<…, String>` (on a function,
//! a closure, a trait method's declaration, an `impl Fn(..) -> ..` bound or a `fn(..) -> ..`
//! pointer type), and each declared code turned straight back into a string
//! (`…Code::Variant.as_str()` followed by `.to_string()`, `.into()` or `.to_owned()`, the chain
//! split over lines or not, whatever type `.into()` makes, and for any enum whose name ends in
//! `Code`), and each error a `map_err` closure turns straight into a string through `.as_str()`
//! (`.map_err(|code| code.as_str().to_string())`, with the same three endings, the closure or the
//! chain split over lines or not, whatever its one argument is called, with `move` or a type on
//! the argument or without, and whatever type `.into()` makes). Comments, string literals
//! and test modules never count, as above; a `#[cfg(test)]` function outside a test module does
//! count, and so does a test module whose `#[cfg(test)]` line is indented.
//! These pins are exact: a pin moves with its file's count in the same change, so it never stands
//! above what the file holds. A file's count falls when its own sites are typed. It rises only when
//! a function the file calls is typed and the caller, which still returns a `String`, turns the
//! code into text at the call: the conversion has moved from the callee to its caller and is
//! counted there, by the number of such calls. The table's total may only fall. A test of one tree
//! cannot hold that, so the total is written out as [`STRING_ERRORS_TOTAL`] and a change that moves
//! it shows the direction in review.
//!
//! Not seen by that count: a `String` error behind an alias (`type R = Result<T, String>`), in a
//! position other than a written return type (a `let`, a field, an inferred closure), nested in
//! another type (`-> Option<Result<T, String>>`, `-> impl Future<Output = Result<T, String>>`),
//! spelt `std::string::String`, or with a path-qualified `Result`; a code whose enum's name does
//! not end in `Code`, or that is named through `Self` (`Self::Variant.as_str().to_string()`), or
//! that is held in a variable or returned by a call before `.as_str()` (`let c = ..;
//! c.as_str().to_string()`, `lease_refusal(error).as_str().to_string()`), unless it is the one
//! argument of a `map_err` closure whose whole body is that chain; a `map_err` closure whose body
//! is a block or a `match`, goes on after the ending (`.to_string() + ".."`), or whose argument is
//! a pattern (`|&code|`, `|mut code|`); `map_err` called by path or with a turbofish; a closure
//! given to another method (`ok_or_else`, `unwrap_or_else`); a receiver in parentheses
//! (`(code).as_str()`); and a code made a string another way
//! (`String::from(..)`, `format!`, `ToString::to_string(&..)`,
//! `.map_err(|refusal| refusal.code().to_string())`). That third form reads the closure's text
//! only: it counts the chain on any argument, whatever its type.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Sites per production file under `src`, relative to the crate directory: upper bounds, which
/// may only be lowered. Those in `agent_import_verification.rs` rose from 3 to 6 when the scan began
/// to count a code with any name after its colon; the file did not change. The one in
/// `agent_failure_code.rs` is where `ArgumentRefusal` writes the argument's name after the code.
const PINNED: &[(&str, usize)] = &[
    ("src/agent.rs", 5),
    ("src/agent_audit_run.rs", 0),
    ("src/agent_bank_statement.rs", 3),
    ("src/agent_bill_trail.rs", 0),
    ("src/agent_cash_flow.rs", 0),
    ("src/agent_cash_projection.rs", 0),
    ("src/agent_catalog.rs", 10),
    ("src/agent_company.rs", 0),
    ("src/agent_company_checkpoint.rs", 0),
    ("src/agent_company_features.rs", 0),
    ("src/agent_delivery.rs", 0),
    ("src/agent_desktop_journal.rs", 0),
    ("src/agent_desktop_journal_review.rs", 0),
    ("src/agent_egress.rs", 0),
    ("src/agent_failure_code.rs", 1),
    ("src/agent_gst_uncertain.rs", 0),
    ("src/agent_import.rs", 4),
    ("src/agent_import_ack.rs", 0),
    ("src/agent_import_amend.rs", 0),
    ("src/agent_import_approval.rs", 0),
    ("src/agent_import_content_review.rs", 0),
    ("src/agent_import_invoice.rs", 2),
    ("src/agent_import_ledger.rs", 0),
    ("src/agent_import_numbering.rs", 0),
    ("src/agent_import_persistence.rs", 0),
    ("src/agent_import_post.rs", 2),
    ("src/agent_import_release.rs", 0),
    ("src/agent_import_settle.rs", 0),
    ("src/agent_import_statement_facts.rs", 0),
    ("src/agent_import_stop.rs", 0),
    ("src/agent_import_transfers.rs", 2),
    ("src/agent_import_verification.rs", 6),
    ("src/agent_lab.rs", 0),
    ("src/agent_lab_import.rs", 2),
    ("src/agent_ledger_candidates.rs", 3),
    ("src/agent_ledgers.rs", 1),
    ("src/agent_master_ledger.rs", 0),
    ("src/agent_master_tools.rs", 1),
    ("src/agent_master_verify.rs", 3),
    ("src/agent_masters.rs", 2),
    ("src/agent_movement.rs", 1),
    ("src/agent_negative_ledgers.rs", 0),
    ("src/agent_negative_stock.rs", 0),
    ("src/agent_outstandings.rs", 1),
    ("src/agent_party_bills.rs", 0),
    ("src/agent_presence.rs", 0),
    ("src/agent_protocol.rs", 0),
    ("src/agent_read_cost.rs", 2),
    ("src/agent_read_profiles.rs", 0),
    ("src/agent_read_validation.rs", 0),
    ("src/agent_responses.rs", 1),
    ("src/agent_statements.rs", 1),
    ("src/agent_stock_by_batch.rs", 0),
    ("src/agent_stock_by_godown.rs", 1),
    ("src/agent_stock_summary.rs", 0),
    ("src/agent_trial_balance.rs", 0),
    ("src/agent_voucher_goods_lines.rs", 1),
    ("src/agent_voucher_parse.rs", 0),
    ("src/agent_voucher_scalars.rs", 0),
    ("src/agent_voucher_search.rs", 3),
    ("src/agent_voucher_summary.rs", 3),
    ("src/agent_voucher_type_class.rs", 0),
    ("src/agent_voucher_window.rs", 1),
    ("src/agent_vouchers.rs", 0),
    ("src/commands.rs", 3),
    ("src/endpoint_coordination.rs", 0),
    ("src/sync/reconciliation.rs", 27),
    ("src/sync/snapshot.rs", 8),
    ("src/tally/approved_import.rs", 0),
    ("src/tally/connection.rs", 20),
    ("src/tally/connector.rs", 10),
    ("src/tally/runtime.rs", 4),
];

/// Whether `text` has the shape of a failure code: lower-case ASCII letters, digits and
/// underscores, starting with a letter and holding at least one underscore.
fn code_shaped(text: &str) -> bool {
    (3..=64).contains(&text.len())
        && text.contains('_')
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Whether `line` opens an inline module: `mod name {`, with any visibility (`pub`, `pub(crate)`,
/// `pub(in path)`).
fn opens_inline_module(line: &str) -> bool {
    let line = line.trim();
    let line = match line.strip_prefix("pub") {
        None => line,
        Some(rest) => {
            let rest = rest.trim_start();
            match rest.strip_prefix('(') {
                Some(inner) => inner
                    .split_once(')')
                    .map_or("", |(_, after)| after.trim_start()),
                None => rest,
            }
        }
    };
    line.starts_with("mod ") && line.ends_with('{')
}

/// `source` without its inline test modules: each `#[cfg(test)]` at the start of a line, then
/// `mod name {`, through the closing `}` that stands alone at the start of a line (rustfmt puts a
/// top-level module's last brace there). Code after such a module still counts, as production
/// code can follow a test seam in the middle of a file. A module that is only declared
/// (`mod tests;`) holds no text here.
fn without_inline_test_modules(source: &str) -> String {
    let mut kept = String::with_capacity(source.len());
    let mut lines = source.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        if line.starts_with("#[cfg(test)]") {
            let mut ahead = lines.clone();
            let module = ahead.find(|next| !next.trim_start().starts_with("#["));
            if module.is_some_and(opens_inline_module) {
                for skipped in lines.by_ref() {
                    if skipped.trim_end_matches(['\r', '\n']) == "}" {
                        break;
                    }
                }
                continue;
            }
        }
        kept.push_str(line);
    }
    kept
}

/// How many failure-code sites `source` holds as strings.
fn string_code_sites(source: &str) -> usize {
    let source = without_inline_test_modules(source);
    let source = source.as_str();
    crate::hand_entry_texts_tests::string_literal_spans(source)
        .into_iter()
        .filter(|(open, close, literal)| {
            let before = source[..*open].trim_end();
            let after = source[*close..].trim_start();
            let made_into_string = [".to_string()", ".to_owned()", ".into()"]
                .iter()
                .any(|call| after.starts_with(call))
                || before.ends_with("String::from(")
                || before.ends_with("ToolFailure::from(");
            let formatted = before.ends_with("format!(")
                && literal
                    .split_once(":{")
                    .is_some_and(|(code, _)| code_shaped(code));
            // `argument_invalid:kind` is a code with the name of what it is about. What follows
            // the colon is not checked, so the rule counts too much rather than too little.
            let code = literal
                .split_once(':')
                .map_or(literal.as_ref(), |(code, _)| code);
            (code_shaped(code) && made_into_string) || formatted
        })
        .count()
}

fn scan(
    directory: &Path,
    relative: &str,
    count: fn(&str) -> usize,
    found: &mut BTreeMap<String, usize>,
    visited: &mut BTreeSet<String>,
) {
    let entries = fs::read_dir(directory).expect("a source directory is readable");
    for entry in entries {
        let entry = entry.expect("a source directory entry is readable");
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative_path = format!("{relative}/{name}");
        if path.is_dir() {
            if name != "tests" {
                scan(&path, &relative_path, count, found, visited);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            let source = fs::read_to_string(&path).expect("a production source file is readable");
            let relative_path = relative_path.trim_start_matches('/').to_string();
            visited.insert(relative_path.clone());
            let sites = count(&source);
            if sites > 0 {
                found.insert(relative_path, sites);
            }
        }
    }
}

#[test]
fn the_scan_counts_string_codes_and_nothing_else() {
    assert_eq!(string_code_sites(r#"Err("some_code".to_string())"#), 1);
    assert_eq!(string_code_sites(r#"x.push("some_code".into());"#), 1);
    assert_eq!(string_code_sites(r#"ToolFailure::from( "some_code" )"#), 1);
    assert_eq!(
        string_code_sites(r#"// "some_code".to_string()"#),
        0,
        "a comment never counts"
    );
    assert_eq!(
        string_code_sites(r#"let q = '"'; Err("some_code".to_string())"#),
        1,
        "a quote in a char literal opens no string"
    );
    assert_eq!(
        string_code_sites(r#"let a = "say \"x\"".len(); Err("some_code".into())"#),
        1,
        "an escaped quote does not close a string"
    );
    assert_eq!(
        string_code_sites(r#"ToolFailure::from("some_code".to_string())"#),
        1
    );
    assert_eq!(string_code_sites(r#"String::from("some_code")"#), 1);
    assert_eq!(
        string_code_sites("Err(\"some_code\"\n        .to_string())"),
        1,
        "a call wrapped onto the next line still counts"
    );
    // Shapes the module documentation lists as not counted yet: these pin that gap, so widening the
    // scan changes them on purpose.
    assert_eq!(
        string_code_sites(r#"const CODE: &str = "some_code"; ToolFailure::from(CODE.to_string())"#),
        0
    );
    assert_eq!(string_code_sites(r#"format!("{key}_invalid")"#), 0);
    assert_eq!(
        string_code_sites(r#"format!("argument_invalid:{name}")"#),
        1
    );
    assert_eq!(
        string_code_sites(r#"Err("argument_invalid:kind".to_string())"#),
        1,
        "a code with the name of its argument counts as the code does"
    );
    assert_eq!(string_code_sites(r#"format!("{} rows", n)"#), 0);
    assert_eq!(string_code_sites(r#"let a = "Some words".to_string();"#), 0);
    assert_eq!(string_code_sites(r#"let a = "nocode".to_string();"#), 0);
    assert_eq!(string_code_sites(r#"json!({"key_name": 1})"#), 0);
    assert_eq!(
        string_code_sites(
            "fn f() {}\n#[cfg(test)]\nmod tests {\n    fn g() { \"some_code\".to_string(); }\n}"
        ),
        0,
        "a test module never counts"
    );
}

#[test]
fn string_failure_codes_only_fall() {
    let mut found = BTreeMap::new();
    let mut visited = BTreeSet::new();
    scan(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        "src",
        string_code_sites,
        &mut found,
        &mut visited,
    );
    let pinned: BTreeMap<&str, usize> = PINNED.iter().copied().collect();
    let mut problems = Vec::new();
    // The floor: a scan that read nothing would find nothing. Every pinned file must have been
    // read (it may hold fewer sites than its pin, or none), and the walk must have read the tree.
    for file in pinned.keys() {
        if !visited.contains(*file) {
            problems.push(format!(
                "{file}: pinned but not read by the scan (moved, or the tree is unreadable)"
            ));
        }
    }
    if visited.len() < 100 {
        problems.push(format!(
            "the scan read only {} production files",
            visited.len()
        ));
    }
    for (file, sites) in &found {
        match pinned.get(file.as_str()) {
            None => problems.push(format!(
                "{file}: {sites} string failure code(s), none allowed"
            )),
            Some(pin) if sites > pin => problems.push(format!("{file}: {sites} > at most {pin}")),
            Some(_) => {}
        }
    }
    let table: String = found
        .iter()
        .map(|(file, sites)| format!("    (\"{file}\", {sites}),\n"))
        .collect();
    assert!(
        problems.is_empty(),
        "A failure code is declared in agent_failure_code.rs, never made from a string (#1942). \
         The pins are upper bounds and may only be lowered.\n{}\nPins as they stand now:\n{table}",
        problems.join("\n")
    );
}

#[test]
fn an_inline_test_module_of_any_visibility_is_skipped_and_the_code_after_it_is_not() {
    for head in [
        "mod seam {",
        "pub mod seam {",
        "pub(crate) mod seam {",
        "pub(in crate::a) mod seam {",
    ] {
        let source = format!(
            "fn a() {{ f(\"first_code\".to_string()); }}\n#[cfg(test)]\n{head}\n    fn b() {{ f(\"test_code\".to_string()); }}\n}}\nfn c() {{ f(\"last_code\".to_string()); }}\n"
        );
        assert_eq!(string_code_sites(&source), 2, "{head}");
    }
    // A module that is only declared, a name that merely starts with `pub`, and a module that is
    // not a test module are all kept.
    for kept in [
        "#[cfg(test)]\nmod tests;\nfn a() { f(\"some_code\".to_string()); }\n",
        "#[cfg(test)]\npubx mod seam {\nfn a() { f(\"some_code\".to_string()); }\n}\n",
        "pub(crate) mod seam {\nfn a() { f(\"some_code\".to_string()); }\n}\n",
    ] {
        assert_eq!(string_code_sites(kept), 1, "{kept:?}");
    }
}

/// The sum of [`STRING_ERRORS_PINNED`], written out so that a change shows which way the total
/// moved. It may only be lowered.
const STRING_ERRORS_TOTAL: usize = 113;

/// `String` errors per production file under `src`, relative to the crate directory, as the module
/// documentation describes: exact counts, whose total may only fall.
const STRING_ERRORS_PINNED: &[(&str, usize)] = &[
    ("src/agent.rs", 22),
    ("src/agent_audit_run.rs", 1),
    ("src/agent_bank_statement.rs", 2),
    ("src/agent_bill_trail.rs", 0),
    ("src/agent_cash_projection.rs", 0),
    ("src/agent_catalog.rs", 7),
    ("src/agent_change_parse.rs", 0),
    ("src/agent_company.rs", 1),
    ("src/agent_company_checkpoint.rs", 0),
    ("src/agent_company_features.rs", 1),
    ("src/agent_desktop_journal.rs", 0),
    ("src/agent_desktop_journal_review.rs", 0),
    ("src/agent_egress.rs", 0),
    ("src/agent_gst_status.rs", 1),
    ("src/agent_gst_uncertain.rs", 1),
    ("src/agent_import.rs", 7),
    ("src/agent_import_amend.rs", 0),
    ("src/agent_import_approval.rs", 0),
    ("src/agent_import_content_review.rs", 0),
    ("src/agent_import_invoice.rs", 6),
    ("src/agent_import_invoice_e_invoice.rs", 2),
    ("src/agent_import_ledger.rs", 1),
    ("src/agent_import_numbering.rs", 0),
    ("src/agent_import_numbering_fixtures.rs", 0),
    ("src/agent_import_persistence.rs", 4),
    ("src/agent_import_post.rs", 8),
    ("src/agent_import_post_on_account.rs", 0),
    ("src/agent_import_release.rs", 0),
    ("src/agent_import_settle.rs", 0),
    ("src/agent_import_statement_facts.rs", 0),
    ("src/agent_import_stop.rs", 0),
    ("src/agent_import_transfers.rs", 0),
    ("src/agent_import_verification.rs", 4),
    ("src/agent_lab.rs", 0),
    ("src/agent_lab_import.rs", 0),
    ("src/agent_ledger_candidates.rs", 0),
    ("src/agent_ledgers.rs", 0),
    ("src/agent_master_ledger.rs", 0),
    ("src/agent_master_tools.rs", 0),
    ("src/agent_master_verify.rs", 0),
    ("src/agent_movement_math.rs", 0),
    ("src/agent_outstandings.rs", 0),
    ("src/agent_party_bills.rs", 0),
    ("src/agent_presence.rs", 2),
    ("src/agent_read_profiles.rs", 1),
    ("src/agent_read_validation.rs", 0),
    ("src/agent_responses.rs", 0),
    ("src/agent_stock_by_batch.rs", 0),
    ("src/agent_stock_by_godown.rs", 0),
    ("src/agent_stock_summary.rs", 0),
    ("src/agent_terms.rs", 0),
    ("src/agent_transfer_pairing.rs", 0),
    ("src/agent_voucher_parse.rs", 0),
    ("src/agent_voucher_scalars.rs", 0),
    ("src/agent_voucher_summary.rs", 0),
    ("src/agent_voucher_type_class.rs", 0),
    ("src/agent_voucher_window.rs", 3),
    ("src/agent_vouchers.rs", 1),
    ("src/commands.rs", 25),
    ("src/commands/all_clients.rs", 3),
    ("src/desktop_terms.rs", 1),
    ("src/endpoint_coordination.rs", 0),
    ("src/reports/bulk_party_statement.rs", 5),
    ("src/tally/approved_import.rs", 0),
    ("src/tally/validators.rs", 4),
];

/// Whether the generic arguments that open at `code[open..]` (just past a `<`) are two or more and
/// end with `String`: the arguments are split at top-level commas, a `->` inside them is not a
/// closing bracket, and a trailing comma is allowed.
fn last_argument_is_string(code: &str, open: usize) -> bool {
    let bytes = code.as_bytes();
    let mut depth = 1usize;
    let mut start = open;
    let mut last = "";
    let mut arguments = 0usize;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'-' if bytes.get(i + 1) == Some(&b'>') => i += 1,
            b'<' | b'(' | b'[' => depth += 1,
            b'>' | b')' | b']' => {
                depth -= 1;
                if depth == 0 {
                    let tail = code[start..i].trim();
                    if !tail.is_empty() {
                        last = tail;
                        arguments += 1;
                    }
                    return arguments >= 2 && last == "String";
                }
            }
            b',' if depth == 1 => {
                last = code[start..i].trim();
                arguments += 1;
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// How many return types in `source` are written `-> Result<…, String>`.
fn string_error_returns(code: &str) -> usize {
    code.match_indices("Result<")
        .filter(|(at, _)| {
            code[..*at].trim_end().ends_with("->")
                && last_argument_is_string(code, at + "Result<".len())
        })
        .count()
}

/// How many declared codes in `code` are turned straight back into a string:
/// `…Code::Variant.as_str()` followed by `.to_string()`, `.into()` or `.to_owned()`.
fn declared_codes_made_strings(code: &str) -> usize {
    code.match_indices(".as_str()")
        .filter(|(at, call)| {
            let before = code[..*at].trim_end();
            let path_start = before
                .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
                .map_or(0, |at| at + 1);
            let segments: Vec<&str> = before[path_start..].split("::").collect();
            let declared = segments.len() >= 2
                && segments[segments.len() - 2].ends_with("Code")
                && segments
                    .iter()
                    .rev()
                    .take(2)
                    .all(|segment| segment.starts_with(|c: char| c.is_ascii_uppercase()));
            let after = code[at + call.len()..].trim_start();
            declared
                && [".to_string()", ".to_owned()", ".into()"]
                    .iter()
                    .any(|made| after.starts_with(made))
        })
        .count()
}

/// How many errors in `code` a `map_err` closure turns straight into a string through `.as_str()`:
/// `.map_err(|name| name.as_str())` followed by `.to_string()`, `.into()` or `.to_owned()`, the
/// closure split over lines or not, whatever its one argument is called, with `move` or a type
/// on the argument or without. The chain is the closure's whole body: one that starts any other
/// way (a block, a `match`, another name) or goes on after the ending is not counted.
fn closure_codes_made_strings(code: &str) -> usize {
    fn identifier(text: &str) -> &str {
        let end = text
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(text.len());
        &text[..end]
    }
    code.match_indices("map_err(")
        .filter(|(at, call)| {
            if !code[..*at].trim_end().ends_with('.') {
                return false;
            }
            let closure = code[at + call.len()..].trim_start();
            let closure = match closure.strip_prefix("move") {
                Some(after) if identifier(after).is_empty() => after.trim_start(),
                _ => closure,
            };
            let Some(rest) = closure.strip_prefix('|') else {
                return false;
            };
            let rest = rest.trim_start();
            let name = identifier(rest);
            if name.is_empty() || name == "_" {
                return false;
            }
            // A type on the argument (`|code: EgressCode|`) runs to the closing bar.
            let after_name = rest[name.len()..].trim_start();
            let after_name = match after_name.strip_prefix(':') {
                Some(typed) => &typed[typed.find('|').unwrap_or(typed.len())..],
                None => after_name,
            };
            let Some(body) = after_name.strip_prefix('|') else {
                return false;
            };
            let body = body.trim_start();
            body.strip_prefix(name)
                .filter(|after| identifier(after).is_empty())
                .and_then(|after| after.trim_start().strip_prefix(".as_str()"))
                .is_some_and(|after| {
                    let after = after.trim_start();
                    // The closure ends at the call's `)`, or at a `,` before it.
                    [".to_string()", ".to_owned()", ".into()"]
                        .iter()
                        .filter_map(|made| after.strip_prefix(made))
                        .any(|end| end.trim_start().starts_with([')', ',']))
                })
        })
        .count()
}

/// How many `String` errors `source` keeps, in code outside its comments, literals and test
/// modules.
fn string_error_sites(source: &str) -> usize {
    let (code, _) = crate::hand_entry_texts_tests::lex(&without_inline_test_modules(source));
    string_error_returns(&code)
        + declared_codes_made_strings(&code)
        + closure_codes_made_strings(&code)
}

#[test]
fn the_string_error_scan_counts_returns_and_declared_codes_made_strings() {
    assert_eq!(string_error_sites("fn f() -> Result<(), String> {}"), 1);
    assert_eq!(
        string_error_sites("fn f() -> Result<Vec<PathBuf>, String> {}"),
        1
    );
    assert_eq!(
        string_error_sites("fn f() -> Result<\n    BTreeMap<String, u8>,\n    String,\n> {}"),
        1,
        "a signature wrapped over lines still counts"
    );
    assert_eq!(
        string_error_sites("let f = |s: u8| -> Result<String, String> { todo!() };"),
        1,
        "a closure's written return type counts"
    );
    assert_eq!(
        string_error_sites("fn f() -> Result<Box<dyn Fn() -> u8>, String> {}"),
        1,
        "an arrow inside the arguments closes nothing"
    );
    assert_eq!(string_error_sites("fn f() -> Result<String, Error> {}"), 0);
    assert_eq!(string_error_sites("fn f() -> Result<String> {}"), 0);
    assert_eq!(
        string_error_sites("fn f() -> Result<(), LockSetError> {}"),
        0
    );
    assert_eq!(
        string_error_sites("let r: Result<(), String> = Ok(());"),
        0,
        "not a return type"
    );
    assert_eq!(
        string_error_sites("Err(ImportFileCode::AdmissionLockUnavailable.as_str().to_string())"),
        1
    );
    assert_eq!(
        string_error_sites(
            "Err(ImportFileCode::AdmissionLockUnavailable\n    .as_str()\n    .to_string())"
        ),
        1,
        "a chain split over lines still counts"
    );
    assert_eq!(
        string_error_sites("Err(super::failure_code::EgressCode::Busy.as_str().into())"),
        1
    );
    assert_eq!(
        string_error_sites("x(SearchCode::Gone.as_str().to_owned())"),
        1
    );
    assert_eq!(
        string_error_sites("unavailable(ImportFileCode::Busy.as_str())"),
        0,
        "a borrowed `&'static str` is not a `String`"
    );
    assert_eq!(
        string_error_sites("Err(ImportFileCode::Busy.into())"),
        0,
        "a typed code is not a string"
    );
    assert_eq!(
        string_error_sites("let s = name.as_str().to_string();"),
        0,
        "only a declared code's path counts"
    );
    assert_eq!(
        string_error_sites("// fn f() -> Result<(), String>\nlet a = \"-> Result<(), String>\";"),
        0,
        "comments and literals never count"
    );
    assert_eq!(
        string_error_sites(
            "fn f() {}\n#[cfg(test)]\nmod tests {\n    fn g() -> Result<(), String> { Ok(()) }\n}"
        ),
        0,
        "a test module never counts"
    );
    // Shapes the module documentation lists as not seen: these pin that gap.
    assert_eq!(string_error_sites("type R = Result<(), String>;"), 0);
    assert_eq!(
        string_error_sites("fn f() -> Result<(), std::string::String> {}"),
        0
    );
    assert_eq!(
        string_error_sites("let c = ImportFileCode::Busy; Err(c.as_str().to_string())"),
        0
    );
    assert_eq!(
        string_error_sites("String::from(ImportFileCode::Busy.as_str())"),
        0
    );
}

#[test]
fn the_string_error_scan_counts_a_code_a_map_err_closure_makes_a_string() {
    assert_eq!(
        string_error_sites("f().map_err(|code| code.as_str().to_string())?"),
        1
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| code.as_str().to_owned())?"),
        1
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| code.as_str().into())?"),
        1
    );
    assert_eq!(
        string_error_sites(
            "f()\n    .map_err(|code| code\n        .as_str()\n        .to_string())"
        ),
        1,
        "a chain split over lines still counts"
    );
    assert_eq!(
        string_error_sites("f().map_err(\n    |code| code.as_str().to_string(),\n)"),
        1,
        "a closure split over lines still counts"
    );
    assert_eq!(
        string_error_sites("f().map_err(|refusal| refusal.as_str().to_string())"),
        1,
        "whatever the argument is called"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code|code.as_str().to_string())"),
        1,
        "no space after the bar"
    );
    assert_eq!(
        string_error_sites("f().map_err(move |code| code.as_str().to_string())"),
        1,
        "a `move` closure"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code: EgressCode| code.as_str().to_string())"),
        1,
        "a type on the argument"
    );
    assert_eq!(
        string_error_sites(
            "f().map_err(|_| ImportFileCode::PersistedFileUnavailable.as_str().to_string())"
        ),
        1,
        "a named variant in a closure is the declared-code form's, counted once"
    );
    assert_eq!(
        string_error_sites("x.map(|code| code.as_str().to_string())"),
        0,
        "a value mapped is not an error"
    );
    assert_eq!(
        string_error_sites("x.try_map_err(|code| code.as_str().to_string())"),
        0,
        "another method whose name ends the same way"
    );
    assert_eq!(
        string_error_sites("Result::map_err(r, |code| code.as_str().to_string())"),
        0,
        "called by path, which the module documentation lists as not seen"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| code.as_str().to_string().len())"),
        0,
        "the chain is not the whole body: no string is made"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| code.as_str().to_string() + \"x\")"),
        0,
        "a body that goes on after the ending, listed as not seen"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| other.as_str().to_string())"),
        0,
        "the body names another value than the argument"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| codes.as_str().to_string())"),
        0,
        "a name that merely starts with the argument's"
    );
    assert_eq!(
        string_error_sites("f().map_err(|e| e.to_string())"),
        0,
        "not made a string through `.as_str()`"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| code.as_str())"),
        0,
        "a borrowed `&'static str` is not a `String`"
    );
    assert_eq!(
        string_error_sites("f().map_err(|refusal| refusal.code().to_string())"),
        0
    );
    assert_eq!(string_error_sites("f().map_err(ImportFileCode::as_str)"), 0);
    assert_eq!(
        string_error_sites(
            "// f().map_err(|code| code.as_str().to_string())\nlet a = \"f().map_err(|code| code.as_str().to_string())\";"
        ),
        0,
        "comments and literals never count"
    );
    assert_eq!(
        string_error_sites(
            "fn f() {}\n#[cfg(test)]\nmod tests {\n    fn g() { h().map_err(|code| code.as_str().to_string()); }\n}"
        ),
        0,
        "a test module never counts"
    );
    // Shapes the module documentation lists as not seen: these pin that gap.
    assert_eq!(
        string_error_sites("f().map_err(|code| { code.as_str().to_string() })"),
        0
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| match code.as_str() { c => c.to_string() })"),
        0
    );
    assert_eq!(string_error_sites("let s = code.as_str().to_string();"), 0);
    assert_eq!(
        string_error_sites("f().map_err(|&code| code.as_str().to_string())"),
        0,
        "a pattern argument"
    );
    assert_eq!(
        string_error_sites("f().map_err(|mut code| code.as_str().to_string())"),
        0,
        "a pattern argument"
    );
    assert_eq!(
        string_error_sites("f().map_err::<String, _>(|code| code.as_str().to_string())"),
        0,
        "a turbofish"
    );
    assert_eq!(
        string_error_sites("f().unwrap_or_else(|code| code.as_str().to_string())"),
        0,
        "a closure given to another method"
    );
    assert_eq!(
        string_error_sites("f().ok_or_else(|| code.as_str().to_string())"),
        0,
        "a closure given to another method"
    );
    assert_eq!(
        string_error_sites("f().map_err(|code| (code).as_str().to_string())"),
        0,
        "a receiver in parentheses"
    );
    // What follows the call does not matter, and the argument's type is not read.
    assert_eq!(
        string_error_sites("f().map_err(|code| code.as_str().to_string()).map(g)"),
        1
    );
    assert_eq!(
        string_error_sites("f().map_err(|text: String| text.as_str().to_string())"),
        1,
        "a `String` copied through `.as_str()` counts too: the argument's type is not read"
    );
}

/// Each file whose count differs from its pin, either way: a file absent from `found` holds 0.
fn exact_pin_problems(
    pinned: &BTreeMap<&str, usize>,
    found: &BTreeMap<String, usize>,
) -> Vec<String> {
    let files: BTreeSet<&str> = pinned
        .keys()
        .copied()
        .chain(found.keys().map(String::as_str))
        .collect();
    files
        .into_iter()
        .filter_map(|file| {
            let sites = found.get(file).copied().unwrap_or(0);
            match pinned.get(file).copied() {
                None => Some(format!("{file}: {sites} `String` error(s), none allowed")),
                Some(pin) if sites > pin => Some(format!("{file}: {sites} > at most {pin}")),
                Some(pin) if sites < pin => Some(format!(
                    "{file}: {sites} < pinned {pin}; lower the pin to {sites}"
                )),
                Some(_) => None,
            }
        })
        .collect()
}

#[test]
fn a_string_error_pin_above_or_below_its_count_fails() {
    let found: BTreeMap<String, usize> = [("src/a.rs".to_string(), 2)].into_iter().collect();
    let check = |pins: &[(&'static str, usize)]| {
        exact_pin_problems(&pins.iter().copied().collect(), &found).len()
    };
    assert_eq!(check(&[("src/a.rs", 2)]), 0);
    assert_eq!(check(&[("src/a.rs", 3)]), 1, "a stale pin fails");
    assert_eq!(check(&[("src/a.rs", 1)]), 1, "a count above its pin fails");
    assert_eq!(check(&[]), 1, "an unpinned file fails");
    assert_eq!(
        check(&[("src/a.rs", 2), ("src/b.rs", 1)]),
        1,
        "a pin on a file with none left fails"
    );
    assert_eq!(check(&[("src/a.rs", 2), ("src/b.rs", 0)]), 0);
}

/// The pins are exact, so a pin above its file's count fails as a pin below it does: a pin moves
/// with its file's count in the same change. Their sum must equal [`STRING_ERRORS_TOTAL`].
#[test]
fn string_error_pins_stay_exact_and_sum_to_the_recorded_total() {
    let mut found = BTreeMap::new();
    let mut visited = BTreeSet::new();
    scan(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        "src",
        string_error_sites,
        &mut found,
        &mut visited,
    );
    let pinned: BTreeMap<&str, usize> = STRING_ERRORS_PINNED.iter().copied().collect();
    let mut problems = Vec::new();
    for file in pinned.keys() {
        if !visited.contains(*file) {
            problems.push(format!(
                "{file}: pinned but not read by the scan (moved, or the tree is unreadable)"
            ));
        }
    }
    if visited.len() < 100 {
        problems.push(format!(
            "the scan read only {} production files",
            visited.len()
        ));
    }
    problems.extend(exact_pin_problems(&pinned, &found));
    let pinned_total: usize = pinned.values().sum();
    if pinned_total != STRING_ERRORS_TOTAL {
        problems.push(format!(
            "the pins sum to {pinned_total}, not to STRING_ERRORS_TOTAL ({STRING_ERRORS_TOTAL})"
        ));
    }
    let table: String = found
        .iter()
        .map(|(file, sites)| format!("    (\"{file}\", {sites}),\n"))
        .collect();
    let total: usize = found.values().sum();
    assert!(
        problems.is_empty(),
        "A failure site returns a typed error, never a `String` (#1942). The pins are exact: a \
         file's pin rises only by the conversions a typed callee moves to it, and the recorded \
         total may only be lowered.\n{}\nPins as they stand now ({total} in all):\n{table}",
        problems.join("\n")
    );
}
