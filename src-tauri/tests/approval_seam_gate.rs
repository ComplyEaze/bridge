//! bridge#583: the scripted answer to the native "approve this Journal" dialog
//! exists only in this crate's own unit tests. This gate holds the source,
//! build configuration and workflows to that; the shipped-binary scan
//! (`scripts/check-no-test-seam.mjs`) proves the result in every artefact.
//!
//! It runs as an integration test, which links the non-test library, so it
//! reads files rather than naming the seam: the seam does not exist here.
//! Each check is a function over text, driven below both on the real files
//! and on a broken copy it must reject, so a check that stops looking fails.
use std::fs;
use std::path::{Path, PathBuf};

const SEAM_ITEMS: [&str; 4] = [
    "test_seam",
    "SCRIPTED_APPROVAL",
    "ScriptedApproval",
    "SEAM_MARKER",
];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri has a parent directory (the repo root)")
        .to_path_buf()
}

fn read(path: impl AsRef<Path>) -> String {
    let path = repo().join(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Problems with how `approved_import.rs` gates the seam: the non-test arm
/// must be exactly the unchanged function, the test arm and module bare
/// `#[cfg(test)]`, and nothing in the file may widen a gate.
fn seam_gate_problems(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().map(str::trim).collect();
    let mut problems = Vec::new();
    // The attribute governing an item: the nearest line above it that is not
    // a comment, so a doc comment between the two changes nothing.
    let attribute_before = |needle: &str| {
        let index = lines.iter().position(|line| *line == needle)?;
        lines[..index]
            .iter()
            .rev()
            .find(|line| !line.starts_with("//"))
            .copied()
    };
    for (item, gate) in [
        ("use confirm as approve;", "#[cfg(not(test))]"),
        ("use test_seam::approve;", "#[cfg(test)]"),
        // The review dialog for a doubted post (#239), gated the same way.
        ("use confirm_review as approve_review;", "#[cfg(not(test))]"),
        ("use test_seam::approve_review;", "#[cfg(test)]"),
        // The one-ledger dialog for a master approval, gated the same way.
        (
            "use confirm_masters_dialog as approve_masters;",
            "#[cfg(not(test))]",
        ),
        ("use test_seam::approve_masters;", "#[cfg(test)]"),
        // The stock-item dialog (#1381), gated the same way.
        (
            "use confirm_stock_item_dialog as approve_stock_item;",
            "#[cfg(not(test))]",
        ),
        ("use test_seam::approve_stock_item;", "#[cfg(test)]"),
        // What a post dialog's own task runs under (#725), gated the same way.
        (
            "use carry_nothing as carry_approval_scope;",
            "#[cfg(not(test))]",
        ),
        ("use test_seam::carry_approval_scope;", "#[cfg(test)]"),
        ("pub(crate) mod test_seam {", "#[cfg(test)]"),
    ] {
        if lines.iter().filter(|line| **line == item).count() != 1 {
            problems.push(format!("expected exactly one `{item}`"));
        } else if attribute_before(item) != Some(gate) {
            problems.push(format!("`{item}` must sit directly under `{gate}`"));
        }
    }
    // Each dialog is asked from exactly one place, and each answer builds only
    // its own type: a post approval and a master approval are an
    // `ApprovedImport` (of their own kind), a review a `ReviewAcknowledged`,
    // and nothing converts one into the other.
    for call_site in [
        "approve(count, preview).await?;\n        Ok(Self {",
        "approve_review(kind, count, preview).await?;\n        Ok(Self(()))",
        "approve_masters(preview).await?;\n        Ok(Self {\n            kind: ApprovedKind::Masters(",
        "approve_stock_item(&preview).await?;\n        Ok(Self {\n            kind: ApprovedKind::Masters(",
    ] {
        if source.matches(call_site).count() != 1 {
            problems.push(format!("expected exactly one call site `{call_site}`"));
        }
    }
    for call in [
        "approve(count, preview)",
        "approve_review(kind, count, preview)",
        "approve_masters(preview)",
        "approve_stock_item(&preview)",
    ] {
        if source.matches(call).count() != 1 {
            problems.push(format!("`{call}` must be called exactly once"));
        }
    }
    if source.contains("impl From<") || source.contains("impl Into<") {
        problems.push("no conversion may exist between the approval types".into());
    }
    // A dialog outliving its call (#725) runs on one task, spawned in one
    // place, under the gated scope; outside tests that scope carries nothing.
    if source.matches("tokio::spawn(").count() != 1
        || source
            .matches("task: tokio::spawn(carry_approval_scope(dialog)),")
            .count()
            != 1
    {
        problems
            .push("a post dialog's task must be spawned once, under carry_approval_scope".into());
    }
    if source
        .matches("#[cfg(not(test))]\nfn carry_nothing<F>(dialog: F) -> F {\n    dialog\n}")
        .count()
        != 1
    {
        problems.push("outside tests, carry_approval_scope must carry nothing".into());
    }
    // Every other way to run code off the calling task, counted (#725): none
    // but the one dialog task above. The one `.spawn(` is a process, the
    // dialog's child (#702 removed the unit tests' `sh` writer), and the bare
    // word is counted too, as the cfg census is, so a form nobody listed is
    // caught.
    for (form, expected) in [
        ("tokio::task::spawn(", 0),
        ("task::spawn(", 0),
        ("spawn_blocking(", 0),
        ("spawn_local(", 0),
        ("JoinSet", 0),
        ("Handle::current()", 0),
        (".spawn(", 1),
        ("spawn", 9),
    ] {
        if source.matches(form).count() != expected {
            problems.push(format!("expected {expected} of `{form}`"));
        }
    }
    problems.extend(widened_test_gates(source));
    problems
}

/// Any attribute that names `test` inside a cfg (`any(test, ..)`,
/// `cfg_attr(test, ..)`) other than a bare `#[cfg(test)]` or
/// `#[cfg(not(test))]` could widen or relocate a seam's gate, including one on
/// an enclosing block or wrapped over several lines, so each attribute is read
/// whole, from `#[` to its closing bracket. Unrelated cfgs are not a seam's
/// business.
fn widened_test_gates(source: &str) -> Vec<String> {
    attributes(source)
        .into_iter()
        .filter(|attribute| {
            attribute.contains("cfg")
                && (attribute.contains("(test") || attribute.contains(",test"))
                && !matches!(attribute.as_str(), "#[cfg(test)]" | "#[cfg(not(test))]")
        })
        .map(|attribute| format!("`{attribute}` could widen the seam's gate"))
        .collect()
}

/// The post's test-only REMOTEID seam (`SCRIPTED_REMOTE_ID`) lives in the post
/// path itself, so that file may carry only bare `cfg(test)` gates, and the
/// seam's two items must each sit under one.
fn remote_id_seam_problems(source: &str) -> Vec<String> {
    let mut problems = widened_test_gates(source);
    let lines: Vec<&str> = source.lines().map(str::trim).collect();
    for item in [
        "tokio::task_local! {",
        "if let Ok(scripted) = SCRIPTED_REMOTE_ID.try_with(|id| *id) {",
        "if let Ok(scripted) = SCRIPTED_REMOTE_IDS.try_with(Clone::clone) {",
    ] {
        let at = lines.iter().position(|line| *line == item);
        if at
            .and_then(|at| at.checked_sub(1))
            .map(|above| lines[above])
            != Some("#[cfg(test)]")
        {
            problems.push(format!("`{item}` must sit directly under `#[cfg(test)]`"));
        }
    }
    problems
}

#[test]
fn the_remote_id_seam_is_gated_by_bare_cfg_test() {
    let source = read("src-tauri/src/agent_import_post.rs");
    assert_eq!(remote_id_seam_problems(&source), Vec::<String>::new());
    for broken in [
        source.replacen(
            "#[cfg(test)]\ntokio::task_local! {",
            "#[cfg(any(test, feature = \"remote-id-seam\"))]\ntokio::task_local! {",
            1,
        ),
        source.replacen(
            "    #[cfg(test)]\n    if let Ok(scripted)",
            "    if let Ok(scripted)",
            1,
        ),
        source.replacen(
            "        #[cfg(test)]\n        if let Ok(scripted) = SCRIPTED_REMOTE_IDS",
            "        if let Ok(scripted) = SCRIPTED_REMOTE_IDS",
            1,
        ),
    ] {
        assert_ne!(
            broken, source,
            "the fabricated breakage must change the source"
        );
        assert!(!remote_id_seam_problems(&broken).is_empty());
    }
}

/// Every outer or inner attribute in `source`, read from `#[` or `#![` to the
/// bracket that closes it, however many lines it spans. Whitespace is removed
/// and string literals are kept only as `""`: a bracket inside a string (say
/// `feature = "x]y"`) neither ends the attribute nor hides what follows it,
/// and a word inside a string is not a cfg predicate.
fn attributes(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Option<String> = None;
    let (mut depth, mut in_string, mut escaped) = (0_i32, false, false);
    for line in source.lines() {
        let trimmed = line.trim();
        if current.is_none() && (trimmed.starts_with("#[") || trimmed.starts_with("#![")) {
            current = Some(String::new());
            depth = 0;
        }
        let Some(text) = current.as_mut() else {
            continue;
        };
        for character in trimmed.chars() {
            if in_string {
                match (escaped, character) {
                    (true, _) => escaped = false,
                    (false, '\\') => escaped = true,
                    (false, '"') => {
                        in_string = false;
                        text.push('"');
                    }
                    _ => {}
                }
                continue;
            }
            match character {
                '"' => {
                    in_string = true;
                    text.push('"');
                }
                '[' => {
                    depth += 1;
                    text.push('[');
                }
                ']' => {
                    depth -= 1;
                    text.push(']');
                }
                c if c.is_whitespace() => {}
                c => text.push(c),
            }
            if depth == 0 && character == ']' {
                break;
            }
        }
        if depth == 0 && !in_string {
            found.push(current.take().unwrap());
        }
    }
    found
}

/// Files outside `approved_import.rs` and `*_tests.rs` that name the seam.
fn seam_users_outside_tests(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).expect("readable source directory") {
            let path = entry.expect("readable entry").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if !name.ends_with(".rs") || name == "approved_import.rs" || name.ends_with("_tests.rs")
            {
                continue;
            }
            let text = fs::read_to_string(&path).expect("UTF-8 source");
            if SEAM_ITEMS.iter().any(|item| text.contains(item)) {
                found.push(path);
            }
        }
    }
    found
}

/// The tracked files a build takes its configuration from (bridge#836): every workflow and
/// composite action, every `.cargo/config` or `.cargo/config.toml` at any depth, every
/// `build.rs`, the root `package.json`, and the scripts and Dockerfile that start cargo.
fn build_configuration_files(tracked: &[String]) -> Vec<&str> {
    const STARTS_CARGO: [&str; 4] = [
        "package.json",
        "scripts/check-no-test-seam.mjs",
        "scripts/package-mcpb.mjs",
        "glama/Dockerfile",
    ];
    tracked
        .iter()
        .map(String::as_str)
        .filter(|path| {
            let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
            path.starts_with(".github/workflows/")
                || path.starts_with(".github/actions/")
                || name == "build.rs"
                || (matches!(name, "config" | "config.toml")
                    && (directory == ".cargo" || directory.ends_with("/.cargo")))
                || STARTS_CARGO.contains(path)
        })
        .collect()
}

/// The repository's tracked files: what a build can be given, unlike an untracked directory or
/// a second checkout under the root.
fn tracked_files() -> Vec<String> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the gate lists the repository's tracked files with git; no network is involved"
    )]
    let output = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(repo())
        .output()
        .expect("git ls-files runs");
    assert!(output.status.success(), "git ls-files must succeed");
    String::from_utf8(output.stdout)
        .expect("UTF-8 paths")
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

/// A file's text with every run of separators made one space: whitespace, U+001F (the separator
/// of `CARGO_ENCODED_RUSTFLAGS`), quotes, brackets, commas and backslash escapes (`\t`, `\n`,
/// `\r`, `\x1f`, `\u001f`, `\u{1f}`, or a lone backslash). A flag split over lines, quoted or
/// escaped then reads as one phrase.
fn normalised(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut separated = false;
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        let mut taken = character.len_utf8();
        let separator = if character == '\\' {
            let escape = &rest[1..];
            for spelled in [
                "x1f", "x1F", "u001f", "u001F", "u{1f}", "u{1F}", "t", "n", "r",
            ] {
                if escape.starts_with(spelled) {
                    taken += spelled.len();
                    break;
                }
            }
            true
        } else {
            character.is_whitespace()
                || matches!(character, '\u{1f}' | '"' | '\'' | '`' | '[' | ']' | ',')
        };
        if separator {
            separated = true;
        } else {
            if separated && !out.is_empty() {
                out.push(' ');
            }
            separated = false;
            out.push(character);
        }
        rest = &rest[taken..];
    }
    out
}

/// Whether `text` begins with the whole word `word`: what follows is not part of an identifier.
fn starts_with_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word).is_some_and(|after| {
        !after
            .chars()
            .next()
            .is_some_and(|next| next.is_alphanumeric() || next == '_')
    })
}

/// The same text as a shell joins it: quotes and backslashes removed rather than made
/// separators, so `te"st"`, `te\\st` and `\\test` read as `test`, and every run of whitespace
/// (or U+001F) made one space.
fn joined(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut separated = false;
    for character in text.chars() {
        if matches!(character, '"' | '\'' | '`' | '\\') {
            continue;
        }
        if character.is_whitespace() || character == '\u{1f}' {
            separated = true;
        } else {
            if separated && !out.is_empty() {
                out.push(' ');
            }
            separated = false;
            out.push(character);
        }
    }
    out
}

/// The `--cfg test` and `rustc-cfg=test` settings in one form of a text.
fn settings_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (flag, separators) in [("--cfg", " = "), ("rustc-cfg=", " ")] {
        for (at, _) in text.match_indices(flag) {
            let value = text[at + flag.len()..].trim_start_matches(|c| separators.contains(c));
            if starts_with_word(value, "test") {
                let end = (at + 60).min(text.len());
                let end = (end..=text.len())
                    .find(|&i| text.is_char_boundary(i))
                    .unwrap_or(end);
                found.push(text[at..end].to_string());
            }
        }
    }
    found
}

/// Settings that give a build `cfg(test)`: a `--cfg` flag whose value is the word `test`, or a
/// build script's `rustc-cfg=test`. They are read from the whole normalised text, where quotes,
/// brackets and escapes separate words; when that finds none, from the text as a shell joins it,
/// where a word written in pieces is one word. `--cfg testing` is not one.
fn cfg_test_settings(text: &str) -> Vec<String> {
    let found = settings_in(&normalised(text));
    if found.is_empty() {
        settings_in(&joined(text))
    } else {
        found
    }
}

/// A build script's `rustc-cfg` emissions that are not a plain literal cfg name other than
/// `test`: a value built by `format!` (`{}`, `{name}`), split from its key, or `test` itself
/// cannot be judged from the text, so it is refused (bridge#836).
fn build_script_cfg_problems(script: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (at, _) in script.match_indices("rustc-cfg") {
        let after = &script[at + "rustc-cfg".len()..];
        let value = after.strip_prefix('=').map(|value| {
            let end = value.find('"').unwrap_or(value.len());
            &value[..end]
        });
        let literal = value.is_some_and(|value| {
            let mut characters = value.chars();
            characters
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
                && characters.all(|c| c.is_ascii_alphanumeric() || c == '_')
                && value != "test"
        });
        if !literal {
            let shown: String = after.chars().take(40).collect();
            problems.push(format!("rustc-cfg{shown}"));
        }
    }
    problems
}

/// A manifest that names its build script: the gate reads only files named `build.rs`, so such
/// a manifest is refused rather than its script left unread. The key is found as TOML spells it
/// (bridge#1399 review): `build` under `[package]` (bare or quoted), the dotted `package.build`
/// at the top of the file (parts bare or quoted), or `build` inside an inline `package = { .. }`.
/// A string value names a script; `build = false` does not.
fn named_build_script(manifest: &str) -> bool {
    let key = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\''))
            .collect()
    };
    let names_a_script = |value: &str| value.trim_start().starts_with(['"', '\'']);
    let mut table = String::new();
    for line in manifest.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            let header = header.trim_start_matches('[');
            table = key(header.split(']').next().unwrap_or(""));
            continue;
        }
        let Some((left, value)) = line.split_once('=') else {
            continue;
        };
        let name = if table.is_empty() {
            key(left)
        } else {
            format!("{table}.{}", key(left))
        };
        if name == "package.build" && names_a_script(value) {
            return true;
        }
        if name == "package" {
            let inner = value.trim().trim_start_matches('{').trim_end_matches('}');
            let names = inner
                .split(',')
                .filter_map(|pair| pair.split_once('='))
                .any(|(inner_key, inner_value)| {
                    key(inner_key) == "build" && names_a_script(inner_value)
                });
            if names {
                return true;
            }
        }
    }
    false
}

/// The gate's whole verdict over a tree, given its tracked paths and a reader: the files it
/// examined, and every problem found.
fn build_configuration_verdict(
    tracked: &[String],
    read: impl Fn(&str) -> String,
) -> (Vec<String>, Vec<String>) {
    let mut examined = Vec::new();
    let mut problems = Vec::new();
    for path in build_configuration_files(tracked) {
        let text = read(path);
        for setting in cfg_test_settings(&text) {
            problems.push(format!("{path} sets cfg(test): {setting}"));
        }
        if path.ends_with("build.rs") {
            for emission in build_script_cfg_problems(&text) {
                problems.push(format!(
                    "{path} emits a cfg not a plain literal: {emission}"
                ));
            }
        }
        examined.push(path.to_string());
    }
    for manifest in tracked
        .iter()
        .filter(|path| path.rsplit('/').next() == Some("Cargo.toml"))
    {
        if named_build_script(&read(manifest)) {
            problems.push(format!(
                "{manifest} names its build script; name it build.rs"
            ));
        }
    }
    (examined, problems)
}

#[test]
fn the_seam_is_gated_by_bare_cfg_test_and_its_non_test_arm_is_the_real_dialog() {
    let source = read("src-tauri/src/tally/approved_import.rs");
    assert_eq!(seam_gate_problems(&source), Vec::<String>::new());
    // The check itself: each way of widening or rewiring the gate is caught.
    for broken in [
        source.replace(
            "#[cfg(test)]\npub(crate) mod test_seam {",
            "#[cfg(any(test, feature = \"approval-seam\"))]\npub(crate) mod test_seam {",
        ),
        source.replace(
            "#[cfg(not(test))]\nuse confirm as approve;",
            "#[cfg(not(debug_assertions))]\nuse confirm as approve;",
        ),
        source.replace(
            "approve(count, preview).await?;",
            "confirm(count, preview).await?;",
        ),
        source.replace(
            "approve_review(kind, count, preview).await?;",
            "confirm_review(count, preview).await?;",
        ),
        source.replace(
            "#[cfg(not(test))]\nuse confirm_review as approve_review;",
            "#[cfg(not(debug_assertions))]\nuse confirm_review as approve_review;",
        ),
        source.replace(
            "#[cfg(test)]\nuse test_seam::approve_review;",
            "use test_seam::approve_review;",
        ),
        source.replace(
            "approve_masters(preview).await?;",
            "confirm_masters_dialog(preview).await?;",
        ),
        source.replace(
            "#[cfg(not(test))]\nuse confirm_masters_dialog as approve_masters;",
            "#[cfg(not(debug_assertions))]\nuse confirm_masters_dialog as approve_masters;",
        ),
        source.replace(
            "#[cfg(test)]\nuse test_seam::approve_masters;",
            "use test_seam::approve_masters;",
        ),
        source.replace(
            "#[cfg(not(test))]\nuse confirm_stock_item_dialog as approve_stock_item;",
            "#[cfg(not(debug_assertions))]\nuse confirm_stock_item_dialog as approve_stock_item;",
        ),
        source.replace(
            "#[cfg(test)]\nuse test_seam::approve_stock_item;",
            "use test_seam::approve_stock_item;",
        ),
        source.replace(
            "approve_stock_item(&preview).await?;",
            "confirm_stock_item_dialog(&preview).await?;",
        ),
        source.replace(
            "approve_stock_item(&preview).await?;\n        Ok(Self {",
            "approve(ONE_STOCK_ITEM, &preview).await?;\n        Ok(Self {",
        ),
        // A master approval must never be answered by the post dialog, nor a
        // post by the one-ledger dialog.
        source.replace(
            "approve_masters(preview).await?;\n        Ok(Self {",
            "approve(ONE_ITEM, preview).await?;\n        Ok(Self {",
        ),
        source.replace(
            "approve(count, preview).await?;\n        Ok(Self {",
            "approve_masters(preview).await?;\n        Ok(Self {",
        ),
        source.replace(
            "approve_review(kind, count, preview).await?;\n        Ok(Self(()))",
            "approve_masters(preview).await?;\n        Ok(Self(()))",
        ),
        // A review answer must never build a post approval.
        source.replace(
            "approve_review(kind, count, preview).await?;\n        Ok(Self(()))",
            "approve(count, preview).await?;\n        Ok(Self(()))",
        ),
        format!(
            "{source}\nimpl From<ReviewAcknowledged> for ApprovedImport {{ fn from(_: ReviewAcknowledged) -> Self {{ unreachable!() }} }}\n"
        ),
        source.replace(
            "#[cfg(test)]\nuse test_seam::approve;",
            "use test_seam::approve;",
        ),
        source.replace(
            "#[cfg(not(test))]\nuse carry_nothing as carry_approval_scope;",
            "#[cfg(not(debug_assertions))]\nuse carry_nothing as carry_approval_scope;",
        ),
        source.replace(
            "#[cfg(test)]\nuse test_seam::carry_approval_scope;",
            "use test_seam::carry_approval_scope;",
        ),
        source.replace(
            "task: tokio::spawn(carry_approval_scope(dialog)),",
            "task: tokio::spawn(test_seam::carry_approval_scope(dialog)),",
        ),
        source.replace(
            "fn carry_nothing<F>(dialog: F) -> F {\n    dialog\n}",
            "fn carry_nothing<F>(dialog: F) -> F {\n    std::hint::black_box(dialog)\n}",
        ),
        format!("{source}\nfn elsewhere() {{ let _ = tokio::spawn(async {{}}); }}\n"),
        format!("{source}\nfn elsewhere() {{ let _ = tokio::task::spawn(async {{}}); }}\n"),
        format!("{source}\nfn elsewhere() {{ let _ = tokio::task::spawn_blocking(|| {{}}); }}\n"),
        format!("{source}\nfn elsewhere() {{ let _ = tokio::task::spawn_local(async {{}}); }}\n"),
        format!("{source}\nfn elsewhere() {{ let _ = tokio::task::JoinSet::<()>::new(); }}\n"),
        format!("{source}\nfn elsewhere() {{ let _ = tokio::runtime::Handle::current(); }}\n"),
        format!("{source}\nfn elsewhere() {{ let _ = std::process::Command::new(\"x\").spawn(); }}\n"),
        format!("{source}\nfn respawned() {{}}\n"),
        source.replace(
            "#[cfg(test)]\nuse test_seam::approve;",
            "#[cfg_attr(test, allow(unused))]\nuse test_seam::approve;",
        ),
        // A bracket inside a string literal must not end the attribute early
        // and hide the `test` that follows it (on an enclosing item, so the
        // seam's own bare `#[cfg(test)]` still sits directly above it).
        source.replace(
            "#[cfg(test)]\npub(crate) mod test_seam {",
            "#[cfg(any(feature = \"x]y\", test))]\nmod scoped {}\n#[cfg(test)]\npub(crate) mod test_seam {",
        ),
        // A widened gate on an enclosing block, wrapped over lines, with the
        // seam's own bare `#[cfg(test)]` left in place inside it.
        source.replace(
            "#[cfg(test)]\npub(crate) mod test_seam {",
            "#[cfg(any(\n    test,\n    feature = \"approval-seam\"\n))]\nmod scoped {}\n#[cfg(test)]\npub(crate) mod test_seam {",
        ),
    ] {
        assert_ne!(
            broken, source,
            "the fabricated breakage must change the source"
        );
        assert!(!seam_gate_problems(&broken).is_empty());
    }
    // Ordinary edits that leave the gate alone pass: a doc comment between an
    // attribute and its item, and an unrelated feature cfg elsewhere.
    for benign in [
        source.replace(
            "#[cfg(test)]\npub(crate) mod test_seam {",
            "#[cfg(test)]\n/// Scripted approvals.\npub(crate) mod test_seam {",
        ),
        format!("{source}\n#[cfg(feature = \"lab-writes\")]\nfn unrelated() {{}}\n"),
        // A word inside a string is not a cfg predicate.
        format!("{source}\n#[cfg(feature = \"test-fixtures\")]\nfn unrelated() {{}}\n"),
    ] {
        assert_ne!(benign, source);
        assert_eq!(seam_gate_problems(&benign), Vec::<String>::new());
    }
}

/// The post path accepts only a post approval: its signature names
/// `ApprovedImport`, so passing a review answer is a compile error (#239).
fn post_path_problems(runtime: &str) -> Vec<String> {
    let signature = "request: super::approved_import::ApprovedImport,";
    let name = "async fn post_approved_import<";
    let start = runtime.find(name).map(|start| start + name.len());
    match start.and_then(|start| {
        runtime[start..]
            .find(')')
            .map(|end| &runtime[start..start + end])
    }) {
        Some(parameters) if parameters.contains(signature) => Vec::new(),
        _ => vec![format!("post_approved_import must take `{signature}`")],
    }
}

#[test]
fn the_post_path_accepts_only_a_post_approval() {
    let runtime = read("src-tauri/src/tally/runtime.rs");
    assert_eq!(post_path_problems(&runtime), Vec::<String>::new());
    let broken = runtime.replace(
        "request: super::approved_import::ApprovedImport,",
        "request: super::approved_import::ReviewAcknowledged,",
    );
    assert_ne!(broken, runtime);
    assert!(!post_path_problems(&broken).is_empty());
}

/// Each subprocess mode runs its own dialog: swapping them would show the
/// post dialog for a review, or answer a review with a post approval (#239).
fn dialog_mode_problems(lib: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for arm in [
        "Some(\"--confirm-journal\") => agent::run_confirmation as fn() -> bool,",
        "Some(\"--confirm-review\") => agent::run_review_confirmation,",
        "Some(\"--confirm-masters\") => agent::run_masters_confirmation,",
        "Some(\"--confirm-release\") => agent::run_release_confirmation,",
        "Some(\"--confirm-settle\") => agent::run_settle_confirmation,",
        "Some(\"--confirm-row-release\") => agent::run_release_rows_confirmation,",
        "Some(\"--confirm-stock-item\") => agent::run_stock_item_confirmation,",
    ] {
        if lib.matches(arm).count() != 1 {
            problems.push(format!("expected exactly one `{arm}`"));
        }
    }
    problems
}

#[test]
fn each_dialog_mode_runs_its_own_dialog() {
    let lib = read("src-tauri/src/lib.rs");
    assert_eq!(dialog_mode_problems(&lib), Vec::<String>::new());
    let release_as_review = lib.replace(
        "agent::run_release_confirmation,",
        "agent::run_review_confirmation,",
    );
    assert_ne!(release_as_review, lib);
    assert!(!dialog_mode_problems(&release_as_review).is_empty());
    let settle_as_release = lib.replace(
        "agent::run_settle_confirmation,",
        "agent::run_release_confirmation,",
    );
    assert_ne!(settle_as_release, lib);
    assert!(!dialog_mode_problems(&settle_as_release).is_empty());
    let rows_as_release = lib.replace(
        "agent::run_release_rows_confirmation,",
        "agent::run_release_confirmation,",
    );
    assert_ne!(rows_as_release, lib);
    assert!(!dialog_mode_problems(&rows_as_release).is_empty());
    let swapped = lib
        .replace("agent::run_confirmation as fn() -> bool,", "SWAP,")
        .replace(
            "agent::run_review_confirmation,",
            "agent::run_confirmation as fn() -> bool,",
        )
        .replace("SWAP,", "agent::run_review_confirmation,");
    assert_ne!(swapped, lib);
    assert!(!dialog_mode_problems(&swapped).is_empty());
    // The one-ledger mode runs only the one-ledger dialog: each other dialog
    // swapped into its arm, and its dialog swapped into another's, is caught.
    for broken in [
        lib.replace(
            "agent::run_masters_confirmation,",
            "agent::run_confirmation as fn() -> bool,",
        ),
        lib.replace(
            "agent::run_masters_confirmation,",
            "agent::run_review_confirmation,",
        ),
        lib.replace(
            "Some(\"--confirm-journal\") => agent::run_confirmation as fn() -> bool,",
            "Some(\"--confirm-journal\") => agent::run_masters_confirmation as fn() -> bool,",
        ),
        lib.replace(
            "Some(\"--confirm-review\") => agent::run_review_confirmation,",
            "Some(\"--confirm-review\") => agent::run_masters_confirmation,",
        ),
        lib.replace("\"--confirm-masters\"", "\"--confirm-ledger\""),
        lib.replace(
            "agent::run_stock_item_confirmation,",
            "agent::run_masters_confirmation,",
        ),
        lib.replace(
            "Some(\"--confirm-masters\") => agent::run_masters_confirmation,",
            "Some(\"--confirm-masters\") => agent::run_stock_item_confirmation,",
        ),
        lib.replace("\"--confirm-stock-item\"", "\"--confirm-stock\""),
    ] {
        assert_ne!(broken, lib);
        assert!(!dialog_mode_problems(&broken).is_empty());
    }
}

/// The block of the queued post whose errors are marked as refused before the
/// intent (#656) must hold no intent and no POST: a refusal from inside it is
/// reported as "nothing was sent". So in `post_approved_import` the block
/// opens once, closes into `PreIntentQueueRefusal` once, holds neither
/// `before_dispatch(` nor `post_probe_xml(`, and both follow it in that order.
fn pre_intent_block_problems(runtime: &str) -> Vec<String> {
    let open = "let (admission_evidence, before_marks, rechecked) = async {";
    let close = "PreIntentQueueRefusal { source }";
    let Some(function) = runtime.find("async fn post_approved_import<") else {
        return vec!["post_approved_import not found".into()];
    };
    let body = &runtime[function..];
    let body = &body[..body.find("\n    }\n").unwrap_or(body.len())];
    if body.matches(open).count() != 1 || body.matches(close).count() != 1 {
        return vec!["expected exactly one marked block in post_approved_import".into()];
    }
    let start = body.find(open).unwrap();
    let end = body.find(close).unwrap();
    if end < start {
        return vec!["the marked block closes before it opens".into()];
    }
    let mut problems = Vec::new();
    let block = &body[start..end];
    for forbidden in ["before_dispatch(", "post_probe_xml("] {
        if block.contains(forbidden) {
            problems.push(format!("`{forbidden}` inside the pre-intent block"));
        }
    }
    let after = &body[end..];
    match (
        after.find("before_dispatch("),
        after.find("post_probe_xml("),
    ) {
        (Some(intent), Some(post)) if intent < post => {}
        _ => problems.push("the intent, then the POST, must follow the block".into()),
    }
    problems
}

#[test]
fn nothing_is_sent_inside_the_pre_intent_block() {
    let runtime = read("src-tauri/src/tally/runtime.rs");
    assert_eq!(pre_intent_block_problems(&runtime), Vec::<String>::new());
    // The check itself: the intent moved into the block, or the block's error
    // left unmarked, is caught.
    let intent_inside = runtime.replacen(
        "let (admission_evidence, before_marks, rechecked) = async {",
        "let (admission_evidence, before_marks, rechecked) = async {\n                        before_dispatch(rechecked).ok();",
        1,
    );
    let unmarked = runtime.replacen("PreIntentQueueRefusal { source }", "source", 1);
    for broken in [intent_inside, unmarked] {
        assert_ne!(broken, runtime);
        assert!(!pre_intent_block_problems(&broken).is_empty());
    }
}

/// The post child's whole entry point: its token, its dialog, and the real
/// stdin and stdout. A test calls `answer_with_token` with its own input,
/// output and dialog, so only this pin covers what the entry point passes.
const POST_ENTRY: &str = "pub fn run_confirmation() -> bool {
    answer_with_token(
        POST_TOKEN_PREFIX,
        show_review,
        std::io::stdin(),
        std::io::stdout(),
    )
}";

/// The review child's whole entry point, as [`POST_ENTRY`].
const REVIEW_ENTRY: &str = "pub fn run_review_confirmation() -> bool {
    answer_with_token(
        REVIEW_TOKEN_PREFIX,
        show_review_acknowledgement,
        std::io::stdin(),
        std::io::stdout(),
    )
}";

/// The one-ledger child's whole entry point, as [`POST_ENTRY`].
const MASTERS_ENTRY: &str = "pub fn run_masters_confirmation() -> bool {
    answer_with_token(
        MASTERS_TOKEN_PREFIX,
        show_create_ledger,
        std::io::stdin(),
        std::io::stdout(),
    )
}";

/// The stock-item child's whole entry point, as [`POST_ENTRY`] (#1381).
const STOCK_ITEM_ENTRY: &str = "pub fn run_stock_item_confirmation() -> bool {
    answer_with_token(
        STOCK_ITEM_TOKEN_PREFIX,
        show_create_stock_item,
        std::io::stdin(),
        std::io::stdout(),
    )
}";

/// The settle child's whole entry point, as [`POST_ENTRY`] (#1709).
const SETTLE_ENTRY: &str = "pub fn run_settle_confirmation() -> bool {
    answer_with_token(
        SETTLE_TOKEN_PREFIX,
        show_settle_acknowledgement,
        std::io::stdin(),
        std::io::stdout(),
    )
}";

/// The row release child's whole entry point, as [`POST_ENTRY`] (#1038).
const RELEASE_ROWS_ENTRY: &str = "pub fn run_release_rows_confirmation() -> bool {
    answer_with_token(
        RELEASE_ROWS_TOKEN_PREFIX,
        show_release_rows_acknowledgement,
        std::io::stdin(),
        std::io::stdout(),
    )
}";

/// The release child's whole entry point, as [`POST_ENTRY`] (#1828).
const RELEASE_ENTRY: &str = "pub fn run_release_confirmation() -> bool {
    answer_with_token(
        RELEASE_TOKEN_PREFIX,
        show_release_acknowledgement,
        std::io::stdin(),
        std::io::stdout(),
    )
}";

/// Each dialog subprocess entry point answers with its own token, after its
/// own dialog, from the real stdin to the real stdout (#635, #687). The
/// parent approves a post only on the post token, so pairing that token with
/// the review dialog would let "I reviewed it" approve a post, and passing a
/// dialog other than the real one would approve with nobody asked. No
/// stand-in test could see either: a stand-in is not this code. Each entry
/// point's whole body is pinned, so a swapped body is caught too, and no
/// other `answer_with_token(` call may appear in the file. A text gate cannot
/// see a call that does not spell that out, such as one through a function
/// pointer, a parenthesised path `(answer_with_token)(…)`, or a `use … as`
/// rename; the lib.rs mode arms, pinned above, are still the only way in.
fn dialog_token_problems(source: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for entry in [
        POST_ENTRY,
        REVIEW_ENTRY,
        RELEASE_ENTRY,
        SETTLE_ENTRY,
        RELEASE_ROWS_ENTRY,
        MASTERS_ENTRY,
        STOCK_ITEM_ENTRY,
    ] {
        if source.matches(entry).count() != 1 {
            problems.push(format!("expected exactly one `{entry}`"));
        }
    }
    if source.matches("answer_with_token(").count() != 8 {
        problems.push("expected the seven entry points and the definition only".into());
    }
    problems
}

#[test]
fn each_dialog_answers_with_its_own_token() {
    let source = read("src-tauri/src/tally/approved_import.rs");
    assert_eq!(dialog_token_problems(&source), Vec::<String>::new());
    let post_as_review = POST_ENTRY.replace("POST_TOKEN_PREFIX", "REVIEW_TOKEN_PREFIX");
    let review_as_post = REVIEW_ENTRY.replace("REVIEW_TOKEN_PREFIX", "POST_TOKEN_PREFIX");
    let post_body = &POST_ENTRY[POST_ENTRY.find('{').unwrap()..];
    let review_body = &REVIEW_ENTRY[REVIEW_ENTRY.find('{').unwrap()..];
    let swapped = source
        .replace(POST_ENTRY, "SWAP_POST")
        .replace(REVIEW_ENTRY, "SWAP_REVIEW")
        .replace(
            "SWAP_POST",
            &format!("pub fn run_confirmation() -> bool {review_body}"),
        )
        .replace(
            "SWAP_REVIEW",
            &format!("pub fn run_review_confirmation() -> bool {post_body}"),
        );
    for broken in [
        source.replace(POST_ENTRY, &POST_ENTRY.replace("show_review,", "show_review_acknowledgement,")),
        source.replace(POST_ENTRY, &post_as_review),
        source.replace(REVIEW_ENTRY, &review_as_post),
        source.replace(
            RELEASE_ENTRY,
            &RELEASE_ENTRY.replace("RELEASE_TOKEN_PREFIX", "REVIEW_TOKEN_PREFIX"),
        ),
        source.replace(
            RELEASE_ENTRY,
            &RELEASE_ENTRY.replace(
                "show_release_acknowledgement,",
                "show_review_acknowledgement,",
            ),
        ),
        source.replace(
            SETTLE_ENTRY,
            &SETTLE_ENTRY.replace("SETTLE_TOKEN_PREFIX", "REVIEW_TOKEN_PREFIX"),
        ),
        source.replace(
            SETTLE_ENTRY,
            &SETTLE_ENTRY.replace(
                "show_settle_acknowledgement,",
                "show_release_acknowledgement,",
            ),
        ),
        source.replace(
            RELEASE_ROWS_ENTRY,
            &RELEASE_ROWS_ENTRY.replace("RELEASE_ROWS_TOKEN_PREFIX", "RELEASE_TOKEN_PREFIX"),
        ),
        source.replace(
            RELEASE_ROWS_ENTRY,
            &RELEASE_ROWS_ENTRY.replace(
                "show_release_rows_acknowledgement,",
                "show_settle_acknowledgement,",
            ),
        ),
        source.replace(POST_ENTRY, &POST_ENTRY.replace("show_review,", "|_, _| true,")),
        source.replace(POST_ENTRY, &POST_ENTRY.replace("std::io::stdin()", "&b\"\"[..]")),
        swapped,
        // The one-ledger entry answers with another dialog's token, or shows
        // another dialog, or no dialog; and another entry answers with the
        // one-ledger token or dialog.
        source.replace(MASTERS_ENTRY, &MASTERS_ENTRY.replace("MASTERS_TOKEN_PREFIX", "POST_TOKEN_PREFIX")),
        source.replace(MASTERS_ENTRY, &MASTERS_ENTRY.replace("MASTERS_TOKEN_PREFIX", "REVIEW_TOKEN_PREFIX")),
        source.replace(MASTERS_ENTRY, &MASTERS_ENTRY.replace("show_create_ledger,", "show_review,")),
        source.replace(MASTERS_ENTRY, &MASTERS_ENTRY.replace("show_create_ledger,", "|_, _| true,")),
        source.replace(MASTERS_ENTRY, &MASTERS_ENTRY.replace("std::io::stdin()", "&b\"\"[..]")),
        source.replace(POST_ENTRY, &POST_ENTRY.replace("POST_TOKEN_PREFIX", "MASTERS_TOKEN_PREFIX")),
        source.replace(REVIEW_ENTRY, &REVIEW_ENTRY.replace("show_review_acknowledgement,", "show_create_ledger,")),
        source.replace(STOCK_ITEM_ENTRY, &STOCK_ITEM_ENTRY.replace("STOCK_ITEM_TOKEN_PREFIX", "MASTERS_TOKEN_PREFIX")),
        source.replace(STOCK_ITEM_ENTRY, &STOCK_ITEM_ENTRY.replace("STOCK_ITEM_TOKEN_PREFIX", "POST_TOKEN_PREFIX")),
        source.replace(STOCK_ITEM_ENTRY, &STOCK_ITEM_ENTRY.replace("show_create_stock_item,", "show_create_ledger,")),
        source.replace(STOCK_ITEM_ENTRY, &STOCK_ITEM_ENTRY.replace("show_create_stock_item,", "|_, _| true,")),
        source.replace(STOCK_ITEM_ENTRY, &STOCK_ITEM_ENTRY.replace("std::io::stdin()", "&b\"\"[..]")),
        source.replace(MASTERS_ENTRY, &MASTERS_ENTRY.replace("show_create_ledger,", "show_create_stock_item,")),
        format!(
            "{source}\nfn extra() -> bool {{ answer_with_token(STOCK_ITEM_TOKEN_PREFIX, |_, _| true, std::io::stdin(), std::io::stdout()) }}\n"
        ),
        format!(
            "{source}\nfn extra() -> bool {{ answer_with_token(MASTERS_TOKEN_PREFIX, |_, _| true, std::io::stdin(), std::io::stdout()) }}\n"
        ),
        format!(
            "{source}\nfn extra() -> bool {{ answer_with_token(POST_TOKEN_PREFIX, |_, _| true, std::io::stdin(), std::io::stdout()) }}\n"
        ),
    ] {
        assert_ne!(broken, source);
        assert!(!dialog_token_problems(&broken).is_empty());
    }
}

/// Where a click becomes the answer (#687). No test can open a real window,
/// and the parent's tests replace the child with a stand-in (#702). So the
/// six native dialog functions (the post, review and release dialog on each
/// platform), `confirm` and `confirm_review`, and the two functions that decide
/// from the child's answer (`confirm_with`, `confirm_review_with`) are pinned
/// here verbatim, with the button labels and the functions that word each
/// title and the post button (#746). On Windows the post dialog's title and its
/// first line (#1780) are the only text that says what Yes does.
/// The file's `cfg` attributes are counted as well: a platform or test split
/// anywhere in it, such as a `#[cfg(windows)]` twin of a pinned function,
/// must change this gate. This pins text, not the platform's behaviour.
const REVIEW_ACK_DIALOG: &str = r#"#[cfg(not(windows))]
fn show_review_acknowledgement(count: VoucherCount, preview: &str) -> bool {
    exit_unless_the_alert_fits(preview);
    rfd::MessageDialog::new()
        .set_title(review_title(count))
        .set_description(preview)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Cancel".into(),
            REVIEW_BUTTON.into(),
        ))
        .show()
        == rfd::MessageDialogResult::Custom(REVIEW_BUTTON.into())
}"#;

const REVIEW_ACK_DIALOG_WINDOWS: &str = r#"#[cfg(windows)]
fn show_review_acknowledgement(count: VoucherCount, preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MB_TOPMOST, MB_YESNOCANCEL,
    };
    let text: Vec<u16> = preview.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = review_question(count)
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // As for `show_review`: measured when it opens, and never returning if it
    // is not wholly on the screen (#1832).
    let answer = super::box_fit::guarded(|owner| {
        // SAFETY: as for `show_review`: both buffers are NUL-terminated and
        // live for the synchronous dialog, and the owner is `guarded`'s hidden
        // window, alive until the box returns.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                // As for the post's box (`show_review`): topmost with
                // MB_SYSTEMMODAL, taking the foreground when Windows lets it,
                // with No as the default button (#1589, #1780).
                MB_YESNOCANCEL
                    | MB_DEFBUTTON2
                    | MB_ICONWARNING
                    | MB_SETFOREGROUND
                    | MB_TOPMOST
                    | MB_SYSTEMMODAL,
            )
        }
    });
    answer == IDYES
}"#;

/// The ledger dialog (the masters twin of [`POST_DIALOG`]): shown for one
/// ledger or a batch, with its own title, its own positive button, and the same
/// Escape/default-No behaviour.
const MASTERS_DIALOG: &str = r#"#[cfg(not(windows))]
fn show_create_ledger(count: VoucherCount, preview: &str) -> bool {
    let Some((title, button)) = masters_words(count) else {
        return false;
    };
    exit_unless_the_alert_fits(preview);
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(preview)
        .set_level(rfd::MessageLevel::Warning)
        // The Cancel label supplies the native Escape action. Creating
        // requires the explicitly matched positive button.
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Cancel".into(),
            button.clone(),
        ))
        .show()
        == rfd::MessageDialogResult::Custom(button)
}"#;

const MASTERS_DIALOG_WINDOWS: &str = r#"#[cfg(windows)]
fn show_create_ledger(count: VoucherCount, preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MB_TOPMOST, MB_YESNOCANCEL,
    };
    // As for the post dialog: No is the default, Escape and close are Cancel.
    let Some((title, _)) = masters_words(count) else {
        return false;
    };
    let text: Vec<u16> = preview.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    // As for `show_review`: measured when it opens, and never returning if it
    // is not wholly on the screen (#1832). Through `guarded` it is also
    // brought to the front once it appears, as the post's box is: its first
    // line tells the person to press Y or N, and in one lab run on Windows 10
    // MB_SETFOREGROUND alone did not give it the keyboard when it opened
    // seconds after the last input went to Tally (#1780).
    let answer = super::box_fit::guarded(|owner| {
        // SAFETY: as for `show_review`: both buffers are NUL-terminated and
        // live for the synchronous dialog, and the owner is `guarded`'s hidden
        // window, alive until the box returns.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                // As for the post's box (`show_review`): topmost with
                // MB_SYSTEMMODAL, taking the foreground when Windows lets it,
                // with No as the default button (#1589, #1780).
                MB_YESNOCANCEL
                    | MB_DEFBUTTON2
                    | MB_ICONWARNING
                    | MB_SETFOREGROUND
                    | MB_TOPMOST
                    | MB_SYSTEMMODAL,
            )
        }
    });
    answer == IDYES
}"#;

/// The stock-item dialog (#1381), for one item only.
const STOCK_ITEM_DIALOG: &str = r#"#[cfg(not(windows))]
fn show_create_stock_item(count: VoucherCount, preview: &str) -> bool {
    let Some((title, button)) = stock_item_words(count) else {
        return false;
    };
    exit_unless_the_alert_fits(preview);
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(preview)
        .set_level(rfd::MessageLevel::Warning)
        // The Cancel label supplies the native Escape action. Creating
        // requires the explicitly matched positive button.
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Cancel".into(),
            button.clone(),
        ))
        .show()
        == rfd::MessageDialogResult::Custom(button)
}"#;

const STOCK_ITEM_DIALOG_WINDOWS: &str = r#"#[cfg(windows)]
fn show_create_stock_item(count: VoucherCount, preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MB_TOPMOST, MB_YESNOCANCEL,
    };
    // As for the ledger dialog: No is the default, Escape and close are Cancel.
    let Some((title, _)) = stock_item_words(count) else {
        return false;
    };
    let text: Vec<u16> = preview.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    // As for `show_create_ledger`: measured when it opens, never returning if
    // it is not wholly on the screen, and brought to the front once it appears.
    let answer = super::box_fit::guarded(|owner| {
        // SAFETY: as for `show_review`: both buffers are NUL-terminated and
        // live for the synchronous dialog, and the owner is `guarded`'s hidden
        // window, alive until the box returns.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                // As for the post's box (`show_review`): topmost with
                // MB_SYSTEMMODAL, taking the foreground when Windows lets it,
                // with No as the default button.
                MB_YESNOCANCEL
                    | MB_DEFBUTTON2
                    | MB_ICONWARNING
                    | MB_SETFOREGROUND
                    | MB_TOPMOST
                    | MB_SYSTEMMODAL,
            )
        }
    });
    answer == IDYES
}"#;

const POST_DIALOG: &str = r#"#[cfg(not(windows))]
fn show_review(count: VoucherCount, preview: &str) -> bool {
    exit_unless_the_alert_fits(preview);
    let (title, button) = post_words(count);
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(preview)
        .set_level(rfd::MessageLevel::Warning)
        // The Cancel label supplies the native Escape action. Posting requires
        // the explicitly matched positive button; Return may leave this dialog open.
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Cancel".into(),
            button.clone(),
        ))
        .show()
        == rfd::MessageDialogResult::Custom(button)
}"#;

const POST_DIALOG_WINDOWS: &str = r#"#[cfg(windows)]
fn show_review(count: VoucherCount, preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MB_TOPMOST, MB_YESNOCANCEL,
    };
    // rfd without common-controls-v6 discards custom labels. Use the existing
    // Win32 dependency so No is the default and Escape/close remain Cancel.
    let text: Vec<u16> = preview.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = post_question(count).encode_utf16().chain(Some(0)).collect();
    // The box cannot scroll: `guarded` measures it when it opens and, if it is
    // not wholly on the screen, never returns (#1832).
    let answer = super::box_fit::guarded(|owner| {
        // SAFETY: Both buffers are NUL-terminated and live for the synchronous
        // dialog; the owner is `guarded`'s hidden window, alive until the box
        // returns. No application state is exposed
        // to callbacks.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                // Topmost: a window the connector opens while Tally fills the
                // screen is otherwise drawn behind it, since a background
                // process may not take the foreground (#1589). MB_TOPMOST alone
                // was seen not to hold when the box opened seconds after the
                // last input went to Tally. With MB_SYSTEMMODAL added the box
                // held it in one lab run on Windows 10, where Tally still took a
                // click and a key while the box was open (#1780). It is also
                // owned by `guarded`'s hidden topmost
                // window, the other way a stand-in box was seen to stay on top
                // (#1780); an owned box has no taskbar button. When Windows lets it,
                // MB_SETFOREGROUND also gives the box the foreground, so a key
                // typed for Tally can answer it; the parent puts a first line on
                // its text that says what Y and N do (#1780). No stays the
                // default button.
                MB_YESNOCANCEL
                    | MB_DEFBUTTON2
                    | MB_ICONWARNING
                    | MB_SETFOREGROUND
                    | MB_TOPMOST
                    | MB_SYSTEMMODAL,
            )
        }
    });
    answer == IDYES
}"#;

/// The post button a batch sees (#746): what `show_review` shows and
/// compares against, so it is pinned with the dialog.
const POST_WORDS: &str = r#"#[cfg(not(windows))]
fn post_words(count: VoucherCount) -> (String, String) {
    match count.batch() {
        None => (
            "ComplyEaze Bridge — approve one voucher".into(),
            POST_LABEL.into(),
        ),
        Some(count) => (
            format!("ComplyEaze Bridge — approve {count} vouchers"),
            format!("Post {count} vouchers"),
        ),
    }
}"#;

/// Each dialog's title for one voucher and for a batch (#746): the review's,
/// then the Windows review's and the Windows post's questions.
const REVIEW_TITLE: &str = r#"#[cfg(not(windows))]
fn review_title(count: VoucherCount) -> String {
    match count.batch() {
        None => "ComplyEaze Bridge — record that you reviewed one voucher".into(),
        Some(count) => format!("ComplyEaze Bridge — record that you reviewed {count} vouchers"),
    }
}"#;

const REVIEW_QUESTION: &str = r#"#[cfg(windows)]
fn review_question(count: VoucherCount) -> String {
    match count.batch() {
        None => "ComplyEaze Bridge — record that you reviewed this voucher?".into(),
        Some(count) => {
            format!("ComplyEaze Bridge — record that you reviewed these {count} vouchers?")
        }
    }
}"#;

/// The invoice-stop release window's own title and Windows question (#1828):
/// neither may name a review or a post.
const RELEASE_TITLE: &str = r#"#[cfg(not(windows))]
fn release_title() -> String {
    "ComplyEaze Bridge — release the invoice stop".into()
}"#;

const RELEASE_QUESTION: &str = r#"#[cfg(windows)]
fn release_question() -> String {
    "ComplyEaze Bridge — release the invoice stop for this company?".into()
}"#;

/// The invoice-stop release dialogs (#1828), pinned as the review's are.
const RELEASE_ACK_DIALOG: &str = r#"#[cfg(not(windows))]
fn show_release_acknowledgement(_count: VoucherCount, preview: &str) -> bool {
    exit_unless_the_alert_fits(preview);
    rfd::MessageDialog::new()
        .set_title(release_title())
        .set_description(preview)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Cancel".into(),
            RELEASE_BUTTON.into(),
        ))
        .show()
        == rfd::MessageDialogResult::Custom(RELEASE_BUTTON.into())
}"#;

const RELEASE_ACK_DIALOG_WINDOWS: &str = r#"#[cfg(windows)]
fn show_release_acknowledgement(_count: VoucherCount, preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MB_TOPMOST, MB_YESNOCANCEL,
    };
    let text: Vec<u16> = preview.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = release_question().encode_utf16().chain(Some(0)).collect();
    // As for `show_review`: measured when it opens, and never returning if it
    // is not wholly on the screen (#1832).
    let answer = super::box_fit::guarded(|owner| {
        // SAFETY: as for `show_review`: both buffers are NUL-terminated and
        // live for the synchronous dialog, and the owner is `guarded`'s hidden
        // window, alive until the box returns.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                // As for the review's box: topmost with MB_SYSTEMMODAL, taking
                // the foreground when Windows lets it, with No as the default
                // button (#1589, #1780).
                MB_YESNOCANCEL
                    | MB_DEFBUTTON2
                    | MB_ICONWARNING
                    | MB_SETFOREGROUND
                    | MB_TOPMOST
                    | MB_SYSTEMMODAL,
            )
        }
    });
    answer == IDYES
}"#;

/// The settle window's own title and Windows question (#1709): neither may
/// name a review or a post.
const SETTLE_TITLE: &str = r#"#[cfg(not(windows))]
fn settle_title() -> String {
    "ComplyEaze Bridge — close this batch".into()
}"#;

const SETTLE_QUESTION: &str = r#"#[cfg(windows)]
fn settle_question() -> String {
    "ComplyEaze Bridge — close this batch for good?".into()
}"#;

/// The settle dialogs (#1709), pinned as the release's are.
const SETTLE_ACK_DIALOG: &str = r#"#[cfg(not(windows))]
fn show_settle_acknowledgement(_count: VoucherCount, preview: &str) -> bool {
    exit_unless_the_alert_fits(preview);
    rfd::MessageDialog::new()
        .set_title(settle_title())
        .set_description(preview)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Cancel".into(),
            SETTLE_BUTTON.into(),
        ))
        .show()
        == rfd::MessageDialogResult::Custom(SETTLE_BUTTON.into())
}"#;

const SETTLE_ACK_DIALOG_WINDOWS: &str = r#"#[cfg(windows)]
fn show_settle_acknowledgement(_count: VoucherCount, preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MB_TOPMOST, MB_YESNOCANCEL,
    };
    let text: Vec<u16> = preview.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = settle_question().encode_utf16().chain(Some(0)).collect();
    // As for `show_review`: measured when it opens, and never returning if it
    // is not wholly on the screen (#1832).
    let answer = super::box_fit::guarded(|owner| {
        // SAFETY: as for `show_review`: both buffers are NUL-terminated and
        // live for the synchronous dialog, and the owner is `guarded`'s hidden
        // window, alive until the box returns.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                // As for the review's box: topmost with MB_SYSTEMMODAL, taking
                // the foreground when Windows lets it, with No as the default
                // button (#1589, #1780).
                MB_YESNOCANCEL
                    | MB_DEFBUTTON2
                    | MB_ICONWARNING
                    | MB_SETFOREGROUND
                    | MB_TOPMOST
                    | MB_SYSTEMMODAL,
            )
        }
    });
    answer == IDYES
}"#;

/// The row release window's own title and Windows question (#1038): neither
/// may name a review or a post.
const RELEASE_ROWS_TITLE: &str = r#"#[cfg(not(windows))]
fn rows_title() -> String {
    "ComplyEaze Bridge — release this batch's rows".into()
}"#;

const RELEASE_ROWS_QUESTION: &str = r#"#[cfg(windows)]
fn rows_question() -> String {
    "ComplyEaze Bridge — release this batch's rows to be built again?".into()
}"#;

/// The row release dialogs (#1038), pinned as the release's are.
const RELEASE_ROWS_ACK_DIALOG: &str = r#"#[cfg(not(windows))]
fn show_release_rows_acknowledgement(_count: VoucherCount, preview: &str) -> bool {
    exit_unless_the_alert_fits(preview);
    rfd::MessageDialog::new()
        .set_title(rows_title())
        .set_description(preview)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Cancel".into(),
            RELEASE_ROWS_BUTTON.into(),
        ))
        .show()
        == rfd::MessageDialogResult::Custom(RELEASE_ROWS_BUTTON.into())
}"#;

const RELEASE_ROWS_ACK_DIALOG_WINDOWS: &str = r#"#[cfg(windows)]
fn show_release_rows_acknowledgement(_count: VoucherCount, preview: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL,
        MB_TOPMOST, MB_YESNOCANCEL,
    };
    let text: Vec<u16> = preview.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = rows_question().encode_utf16().chain(Some(0)).collect();
    // As for `show_review`: measured when it opens, and never returning if it
    // is not wholly on the screen (#1832).
    let answer = super::box_fit::guarded(|owner| {
        // SAFETY: as for `show_review`: both buffers are NUL-terminated and
        // live for the synchronous dialog, and the owner is `guarded`'s hidden
        // window, alive until the box returns.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                // As for the review's box: topmost with MB_SYSTEMMODAL, taking
                // the foreground when Windows lets it, with No as the default
                // button (#1589, #1780).
                MB_YESNOCANCEL
                    | MB_DEFBUTTON2
                    | MB_ICONWARNING
                    | MB_SETFOREGROUND
                    | MB_TOPMOST
                    | MB_SYSTEMMODAL,
            )
        }
    });
    answer == IDYES
}"#;

/// Which subprocess mode and token each kind of acknowledgement uses (#1828):
/// a release shown in the review's mode would be titled a review again, and one
/// answered with the review's token could be answered by the review dialog.
const REVIEW_KIND_CHILD: &str = r#"    fn child(self) -> (&'static str, &'static str) {
        match self {
            Self::Review => ("--confirm-review", REVIEW_TOKEN_PREFIX),
            Self::StopRelease => ("--confirm-release", RELEASE_TOKEN_PREFIX),
            Self::Settle => ("--confirm-settle", SETTLE_TOKEN_PREFIX),
            Self::RowRelease => ("--confirm-row-release", RELEASE_ROWS_TOKEN_PREFIX),
        }
    }"#;

const POST_QUESTION: &str = r#"#[cfg(windows)]
fn post_question(count: VoucherCount) -> String {
    match count.batch() {
        None => "ComplyEaze Bridge — post this voucher?".into(),
        Some(count) => format!("ComplyEaze Bridge — post {count} vouchers?"),
    }
}"#;

/// What the parent writes above a dialog's text (#1780): the answer text, in
/// the words of that platform's buttons, and the check that what the box will
/// show is within its caps. The child shows what it is sent, so these decide
/// what a person reads before the details.
const ANSWER_EFFECT: &str = r#"fn answer_effect(shown: Shown, count: VoucherCount) -> (String, &'static str) {
    match shown {
        Shown::Post => (
            format!("post {} into Tally", these_vouchers(count)),
            "Nothing is posted until you answer.",
        ),
        Shown::Review => (
            format!("record that you reviewed {}", these_vouchers(count)),
            "Nothing is recorded until you answer.",
        ),
        Shown::StopRelease => (
            "release the invoice stop for this company, so that ComplyEaze Bridge builds and \
             posts invoices for it again"
                .into(),
            "Nothing is released until you answer.",
        ),
        Shown::Settle => (
            format!(
                "close this batch in ComplyEaze Bridge for good, so that it never sends {} again",
                these_vouchers(count)
            ),
            "Nothing is closed until you answer.",
        ),
        Shown::RowRelease => (
            "release this batch's rows in ComplyEaze Bridge, so that they can be built and posted \
             again"
                .into(),
            "Nothing is released until you answer.",
        ),
        Shown::Masters => (
            match count.batch() {
                None => "create this ledger in Tally".into(),
                Some(count) => format!("create these {count} ledgers in Tally"),
            },
            "Nothing is created until you answer.",
        ),
        Shown::StockItem => (
            "create this stock item in Tally".into(),
            "Nothing is created until you answer.",
        ),
    }
}"#;

const ANSWER_TEXT: &str = r#"#[cfg(not(windows))]
fn answer_text(shown: Shown, count: VoucherCount) -> String {
    let (yes, nothing) = answer_effect(shown, count);
    let button = match shown {
        Shown::Post => post_words(count).1,
        Shown::Review => REVIEW_BUTTON.to_string(),
        Shown::StopRelease => RELEASE_BUTTON.to_string(),
        Shown::Settle => SETTLE_BUTTON.to_string(),
        Shown::RowRelease => RELEASE_ROWS_BUTTON.to_string(),
        Shown::Masters => masters_words(count).map_or_else(String::new, |words| words.1),
        Shown::StockItem => stock_item_words(count).map_or_else(String::new, |words| words.1),
    };
    wrapped(
        &format!("Click \"{button}\" to {yes}. Click Cancel to cancel. {nothing}"),
        usize::MAX,
    )
}"#;

const ANSWER_TEXT_WINDOWS: &str = r#"#[cfg(windows)]
fn answer_text(shown: Shown, count: VoucherCount) -> String {
    let (yes, nothing) = answer_effect(shown, count);
    wrapped(
        &format!("Press Y (or click Yes) to {yes}. Press N (or click No) to cancel. {nothing}"),
        ANSWER_WIDTH,
    )
}"#;

const DISPLAYED_TEXT: &str = r#"fn displayed_text(shown: Shown, count: VoucherCount, preview: &str) -> String {
    let answer = answer_text(shown, count);
    match (shown, preview.split_once("\n\n")) {
        (Shown::StopRelease, Some((statement, rest))) => {
            format!("{statement}\n\n{answer}\n\n{rest}")
        }
        _ => format!("{answer}\n\n{preview}"),
    }
}"#;

const MAC_ALERT_CHECK: &str = r#"#[cfg(not(windows))]
fn alert_top(screen: ScreenSpan) -> f64 {
    ALERT_TOP_FROM_SCREEN_TOP
        .max(screen.visible_top + ALERT_TOP_BELOW_VISIBLE_TOP)
        .max(screen.height * ALERT_TOP_SHARE_OF_HEIGHT)
}"#;

const MAC_ALERT_FITS: &str = r#"#[cfg(not(windows))]
fn alert_fits(text_height: f64, screen: ScreenSpan) -> bool {
    text_height.is_finite()
        && text_height >= 0.0
        && alert_top(screen) + ALERT_CHROME + text_height + ALERT_SLACK <= screen.visible_bottom
}"#;

const MAC_ALERT_EXIT: &str = r#"#[cfg(not(windows))]
fn exit_unless_the_alert_fits(text: &str) {
    match measured_alert(text) {
        Some((height, screens)) if alert_fits_every_screen(height, &screens) => {}
        Some(_) => std::process::exit(super::box_fit::DOES_NOT_FIT_EXIT),
        None => std::process::exit(0),
    }
}"#;

const MAC_ALERT_EVERY_SCREEN: &str = r#"#[cfg(not(windows))]
fn alert_fits_every_screen(text_height: f64, screens: &[ScreenSpan]) -> bool {
    !screens.is_empty()
        && screens
            .iter()
            .all(|screen| alert_fits(text_height, *screen))
}"#;

const MAC_ALERT_TEXT_HEIGHT: &str = r#"#[cfg(target_os = "macos")]
fn alert_text_height(text: &str) -> f64 {
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSFont, NSFontAttributeName, NSStringDrawingOptions, NSStringNSExtendedStringDrawing,
    };
    use objc2_foundation::{NSDictionary, NSSize, NSString};
    let font = NSFont::systemFontOfSize(ALERT_FONT_POINTS);
    // SAFETY: an AppKit constant, read once.
    let key = unsafe { NSFontAttributeName };
    let attributes = NSDictionary::<_, AnyObject>::from_slices(&[key], &[font.as_ref()]);
    // SAFETY: the attributes map the font key to an `NSFont`, the type AppKit
    // reads for it.
    let rect = unsafe {
        NSString::from_str(text).boundingRectWithSize_options_attributes_context(
            NSSize::new(ALERT_TEXT_WIDTH, 1.0e7),
            NSStringDrawingOptions::UsesLineFragmentOrigin
                | NSStringDrawingOptions::UsesFontLeading,
            Some(&attributes),
            None,
        )
    };
    rect.size.height.ceil()
}"#;

const MAC_ALERT_SCREENS: &str = r#"#[cfg(target_os = "macos")]
fn alert_screens() -> Option<Vec<ScreenSpan>> {
    let main_thread = objc2::MainThreadMarker::new()?;
    let screens = objc2_app_kit::NSScreen::screens(main_thread)
        .iter()
        .map(|screen| {
            let (frame, visible) = (screen.frame(), screen.visibleFrame());
            let top = frame.origin.y + frame.size.height;
            ScreenSpan {
                height: frame.size.height,
                visible_top: top - (visible.origin.y + visible.size.height),
                visible_bottom: top - visible.origin.y,
            }
        })
        .collect::<Vec<_>>();
    (!screens.is_empty()).then_some(screens)
}"#;

const FITS_THE_BOX: &str = r#"fn fits_the_box(shown: Shown, count: VoucherCount, displayed: &str) -> bool {
    if shown == Shown::StopRelease {
        return true;
    }
    let (lines, chars) = match count.batch() {
        None => (ONE_VOUCHER_LINES, ONE_VOUCHER_CHARS),
        Some(_) => (BATCH_LINES, BATCH_CHARS),
    };
    let (extra_lines, extra_chars) = answer_reserve();
    let answer_lines = answer_text(shown, count).lines().count();
    displayed.lines().count() <= lines + extra_lines
        && displayed.chars().count() <= chars + extra_chars
        && displayed
            .lines()
            .skip(answer_lines)
            .all(|line| line.chars().count() <= ANSWER_WIDTH)
}"#;

const CONFIRM_WITH: &str = r#"async fn confirm_with(
    executable: &std::path::Path,
    count: VoucherCount,
    preview: &str,
) -> Result<(), PostDialogRefusal> {
    if preview.len() > MAX_PREVIEW_BYTES {
        return Err(PostDialogRefusal::TooLarge);
    }
    match nonce_bound_dialog(
        executable,
        "--confirm-journal",
        POST_TOKEN_PREFIX,
        count,
        preview,
    )
    .await
    {
        // A box that did not fit the screen is a refusal whatever else the
        // child printed: the text is too large for this person's screen.
        Ok(answer) if answer.box_did_not_fit => {
            note_box_did_not_fit();
            Err(PostDialogRefusal::TooLarge)
        }
        Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),
        // A person's decline is no token and exit 1: `run_confirmation`
        // returns false. A clean exit without the token is never that; it is
        // an executable that does not answer with this token, such as one
        // ignoring the flag, or a build from before #635 whose dialog ran.
        Ok(answer) if answer.exited_cleanly => Err(PostDialogRefusal::Unavailable),
        Ok(_) => Err(PostDialogRefusal::Declined),
        Err(DialogFailure::Unavailable) => Err(PostDialogRefusal::Unavailable),
        Err(DialogFailure::TimedOut) => Err(PostDialogRefusal::TimedOut),
    }
}"#;

const CONFIRM_REVIEW_WITH: &str = r#"async fn confirm_review_with(
    executable: &std::path::Path,
    kind: ReviewKind,
    count: VoucherCount,
    preview: &str,
) -> Result<(), ReviewDialogRefusal> {
    if preview.len() > MAX_PREVIEW_BYTES {
        return Err(ReviewDialogRefusal::TooLarge);
    }
    let (mode, prefix) = kind.child();
    match nonce_bound_dialog(executable, mode, prefix, count, preview).await {
        Ok(answer) if answer.box_did_not_fit => Err(ReviewDialogRefusal::TooLarge),
        Ok(answer) if answer.token_matched => Ok(()),
        // A person's decline is no token and exit 1: `run_review_confirmation`
        // and `run_release_confirmation` return false. A clean exit without
        // the token is never that; it is an executable that is not this
        // dialog, such as one ignoring the flag (#689).
        Ok(answer) if answer.exited_cleanly => Err(ReviewDialogRefusal::Unavailable),
        Ok(_) => Err(ReviewDialogRefusal::Declined),
        Err(DialogFailure::Unavailable) => Err(ReviewDialogRefusal::Unavailable),
        Err(DialogFailure::TimedOut) => Err(ReviewDialogRefusal::TimedOut),
    }
}"#;

/// `box_fit::guarded`, the Windows dialog's fit check, verbatim (#1832). Both
/// Windows dialogs answer through it, so an edit that lets `Unavailable` or a
/// box that did not fit return a result would approve with no box or a
/// clipped one.
const BOX_FIT_GUARDED: &str = r#"#[cfg(windows)]
pub(crate) fn guarded(show: impl FnOnce(windows_sys::Win32::Foundation::HWND) -> i32) -> i32 {
    if !windows_hook::make_dpi_aware() {
        // Rectangles could not be read in one unit, so no box is shown. Said on
        // the error output, so a run by hand on an older Windows names the cause.
        use std::io::Write;
        let _ = writeln!(
            std::io::stderr(),
            "box-fit: not per-monitor DPI aware (Windows 10 version 1703 or later is needed): no box shown"
        );
        std::process::exit(0);
    }
    let Some(hook) = windows_hook::install() else {
        // No way to measure the box, so none is shown.
        std::process::exit(0);
    };
    let front = windows_hook::Front::start();
    // A box owned by a topmost window stays above Tally where its own topmost
    // flag was seen not to be kept (#1780). Made after the hook, on this
    // thread, and never shown; the hook does not measure it if Windows
    // activates it as the box closes, so the fit check measures only the box.
    // Destroyed once the box has returned.
    let owner = windows_hook::TopmostOwner::create();
    let result = show(
        owner
            .as_ref()
            .map_or(std::ptr::null_mut(), windows_hook::TopmostOwner::handle),
    );
    drop(owner);
    let seen = windows_hook::seen();
    drop(front);
    drop(hook);
    match outcome(result, seen) {
        Outcome::Answered(result) => result,
        Outcome::DoesNotFit => std::process::exit(DOES_NOT_FIT_EXIT),
        Outcome::Unavailable => std::process::exit(0),
    }
}"#;

/// The hook that restores an iconic box, measures it and cancels one that does
/// not fit, verbatim (#1832, #2569). An edit that measured nothing, or always
/// found a fit, would leave the unit-tested outcome logic intact and measure nothing.
const BOX_FIT_HOOK: &str = r#"#[cfg(windows)]
mod windows_hook {
    use super::{needs_restore, Rect, Seen};
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::Arc;
    use std::time::Duration;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, CallNextHookEx, CreateWindowExW, DestroyWindow, EnumThreadWindows,
        FlashWindowEx, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, PostMessageW, SetForegroundWindow, SetWindowsHookExW, ShowWindow,
        UnhookWindowsHookEx, FLASHWINFO, FLASHW_ALL, FLASHW_TIMERNOFG, HCBT_ACTIVATE, HHOOK,
        IDCANCEL, SW_RESTORE, WH_CBT, WM_COMMAND, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
    }

    /// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`, a pseudo handle.
    const PER_MONITOR_AWARE_V2: isize = -4;

    /// Make this process per-monitor DPI aware (version 2), before any window
    /// exists, so that a window's rectangle and its monitor's work area are
    /// both physical pixels on every monitor. `false` if the process is not
    /// in that mode afterwards: the three functions are looked up when they
    /// are called, so that a Windows that lacks them (before Windows 10
    /// version 1703) still starts the program and simply shows no box.
    pub(super) fn make_dpi_aware() -> bool {
        let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        // SAFETY: `user32` is a NUL-terminated wide string that outlives the
        // call; the module is already loaded by the program's own imports.
        let module = unsafe { GetModuleHandleW(user32.as_ptr()) };
        if module.is_null() {
            return false;
        }
        let find = |name: &'static [u8]| -> *const c_void {
            debug_assert_eq!(name.last(), Some(&0));
            // SAFETY: `module` is a loaded module and `name` is a
            // NUL-terminated ASCII name.
            unsafe { GetProcAddress(module, name.as_ptr()) }
        };
        let set = find(b"SetProcessDpiAwarenessContext\0");
        let get = find(b"GetThreadDpiAwarenessContext\0");
        let same = find(b"AreDpiAwarenessContextsEqual\0");
        if set.is_null() || get.is_null() || same.is_null() {
            return false;
        }
        // SAFETY: each pointer is the address of the exported function of
        // that name, whose signature is the one given here (user32.dll).
        unsafe {
            let set = std::mem::transmute::<
                *const c_void,
                unsafe extern "system" fn(*mut c_void) -> i32,
            >(set);
            let get = std::mem::transmute::<
                *const c_void,
                unsafe extern "system" fn() -> *mut c_void,
            >(get);
            let same = std::mem::transmute::<
                *const c_void,
                unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32,
            >(same);
            set(PER_MONITOR_AWARE_V2 as *mut c_void);
            same(get(), PER_MONITOR_AWARE_V2 as *mut c_void) != 0
        }
    }

    /// A helper thread that, once, when the box first appears, tries to bring
    /// it to the front, and flashes its taskbar button if Windows refuses. A
    /// background process is often refused the foreground, and a box nobody
    /// sees is a box nobody answers. It never takes the foreground back after
    /// that single attempt, so a person who moves to another window is not
    /// pulled away from it. It stops when dropped. A box with an owner has no
    /// taskbar button (#1780), so the flash then reaches only its title bar,
    /// and the box's place on top is what shows it.
    pub(super) struct Front {
        stop: Arc<AtomicBool>,
        worker: Option<std::thread::JoinHandle<()>>,
    }

    impl Front {
        /// Start the helper for the box this thread is about to show.
        pub(super) fn start() -> Front {
            let stop = Arc::new(AtomicBool::new(false));
            // SAFETY: no arguments; reads this thread's id.
            let owner = unsafe { GetCurrentThreadId() };
            let flag = Arc::clone(&stop);
            let worker = std::thread::Builder::new()
                .spawn(move || raise_once_shown(owner, &flag))
                .ok();
            Front { stop, worker }
        }
    }

    impl Drop for Front {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    /// The box's owner (#1780): a hidden, topmost tool window of the box's own
    /// thread, never shown, destroyed when dropped. A window owned by a topmost
    /// window is kept above every window that is not topmost; the owner is a
    /// tool window and the box an owned one, so neither has a taskbar button.
    pub(super) struct TopmostOwner(HWND);

    thread_local! {
        /// The owner this thread made, or null. The hook, which runs on the
        /// same thread, does not measure it: Windows may activate a box's
        /// owner as the box closes, and the owner's empty rectangle would read
        /// as a box that did not fit, refusing an answer already given.
        static OWNER: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
        /// Nested activations during a restore call the next hook only: they
        /// must not issue another restore or overwrite the box's fit state.
        static RESTORING: Cell<bool> = const { Cell::new(false) };
    }

    impl TopmostOwner {
        /// A new owner, or `None` if Windows refuses to make one.
        pub(super) fn create() -> Option<Self> {
            let class: Vec<u16> = "Static".encode_utf16().chain(Some(0)).collect();
            // SAFETY: a system class's NUL-terminated name that outlives the
            // call, no title, no parent, menu, instance or creation data; the
            // handle returned is checked before it is used.
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            if window.is_null() {
                return None;
            }
            OWNER.with(|owner| owner.set(window));
            Some(Self(window))
        }

        /// The owner's handle, for `MessageBoxW`.
        pub(super) fn handle(&self) -> HWND {
            self.0
        }
    }

    impl Drop for TopmostOwner {
        fn drop(&mut self) {
            // SAFETY: the handle came from `CreateWindowExW` on this thread and
            // is destroyed once, here.
            unsafe {
                DestroyWindow(self.0);
            }
            OWNER.with(|owner| owner.set(std::ptr::null_mut()));
        }
    }

    unsafe extern "system" fn first_visible(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the address of the `HWND` slot `box_of` passed.
        let slot = unsafe { &mut *(found as *mut HWND) };
        // SAFETY: `window` is a handle Windows is enumerating.
        if unsafe { IsWindowVisible(window) } != 0 {
            *slot = window;
            0
        } else {
            1
        }
    }

    /// The first visible top-level window of `thread`, or null.
    fn box_of(thread: u32) -> HWND {
        let mut found: HWND = std::ptr::null_mut();
        // SAFETY: the callback only writes the slot whose address is passed,
        // which outlives the call.
        unsafe {
            EnumThreadWindows(
                thread,
                Some(first_visible),
                &mut found as *mut HWND as LPARAM,
            );
        }
        found
    }

    /// Try to make `window` the foreground window; if Windows refuses, flash
    /// its taskbar button until it is.
    fn raise(window: HWND) {
        // SAFETY: every handle is one just read from Windows; the input
        // attachment is undone before returning.
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground == window {
                return;
            }
            let me = GetCurrentThreadId();
            let other = if foreground.is_null() {
                0
            } else {
                GetWindowThreadProcessId(foreground, std::ptr::null_mut())
            };
            let attached = other != 0 && other != me && AttachThreadInput(me, other, 1) != 0;
            SetForegroundWindow(window);
            BringWindowToTop(window);
            if attached {
                AttachThreadInput(me, other, 0);
            }
            if GetForegroundWindow() != window {
                let flash = FLASHWINFO {
                    cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                    hwnd: window,
                    dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
                    uCount: 0,
                    dwTimeout: 0,
                };
                FlashWindowEx(&flash);
            }
        }
    }

    fn raise_once_shown(owner: u32, stop: &AtomicBool) {
        // About ten seconds to appear: the box has long appeared by then.
        for _ in 0..100 {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let window = box_of(owner);
            if !window.is_null() {
                raise(window);
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// What the hook has seen, for this process's one box (0 nothing, 1 fits,
    /// 2 does not fit).
    static SEEN: AtomicU8 = AtomicU8::new(0);

    pub(super) fn seen() -> Seen {
        match SEEN.load(Ordering::SeqCst) {
            1 => Seen::Fits,
            2 => Seen::DoesNotFit,
            _ => Seen::Nothing,
        }
    }

    fn remember(seen: Seen) {
        SEEN.store(
            match seen {
                Seen::Nothing => 0,
                Seen::Fits => 1,
                Seen::DoesNotFit => 2,
            },
            Ordering::SeqCst,
        );
    }

    /// The hook, removed when it is dropped.
    pub(super) struct Hook(HHOOK);

    impl Drop for Hook {
        fn drop(&mut self) {
            // SAFETY: the handle came from `SetWindowsHookExW` and is removed
            // once, here.
            unsafe {
                UnhookWindowsHookEx(self.0);
            }
        }
    }

    /// Install a computer-based-training hook on this thread, the one that is
    /// about to show the box. `None` if Windows refuses.
    pub(super) fn install() -> Option<Hook> {
        remember(Seen::Nothing);
        // SAFETY: `on_activate` is an `extern "system"` function with the
        // hook procedure's signature; a null module handle with this thread's
        // id hooks this thread only.
        let handle = unsafe {
            SetWindowsHookExW(
                WH_CBT,
                Some(on_activate),
                std::ptr::null_mut(),
                GetCurrentThreadId(),
            )
        };
        (!handle.is_null()).then_some(Hook(handle))
    }

    /// The rectangle of `window` and the work area of the monitor nearest to
    /// it, in the same unit. `None` if either cannot be read.
    fn measure(window: HWND) -> Option<(Rect, Rect)> {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `window` is the window being activated and `rect` is a
        // live out-parameter of the right type.
        if unsafe { GetWindowRect(window, &mut rect) } == 0 {
            return None;
        }
        // SAFETY: as above.
        let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        if monitor.is_null() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        // SAFETY: `monitor` is a handle just returned for this window and
        // `info` has its `cbSize` set, as the call requires.
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return None;
        }
        let rect = Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        let work = Rect {
            left: info.rcWork.left,
            top: info.rcWork.top,
            right: info.rcWork.right,
            bottom: info.rcWork.bottom,
        };
        Some((rect, work))
    }

    /// Whether `window` lies wholly inside the work area of the monitor
    /// nearest to it. Any failure to read either is "does not fit". One line
    /// of the numbers goes to the process's own error output (the parent
    /// discards it; a person running the dialog by hand can read it).
    fn fits(window: HWND) -> bool {
        let measured = measure(window);
        let fitted = measured.is_some_and(|(rect, work)| rect.is_wholly_inside(work));
        let _ = match measured {
            Some((r, w)) => writeln!(
                std::io::stderr(),
                "box-fit: box=({},{},{},{}) work=({},{},{},{}) fits={fitted}",
                r.left,
                r.top,
                r.right,
                r.bottom,
                w.left,
                w.top,
                w.right,
                w.bottom
            ),
            None => writeln!(std::io::stderr(), "box-fit: not readable fits=false"),
        };
        fitted
    }

    /// The hook procedure: when the box is about to be activated, restore it if
    /// minimised, then measure it; if it does not fit, post it a Cancel and
    /// remember that it did not. The box's owner is not the box and is not measured.
    unsafe extern "system" fn on_activate(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HCBT_ACTIVATE as i32 && wparam as HWND != OWNER.with(Cell::get) {
            let window = wparam as HWND;
            if !RESTORING.with(Cell::get) {
                // SAFETY: `window` is the box being activated.
                let iconic = unsafe { IsIconic(window) } != 0;
                if needs_restore(iconic) {
                    RESTORING.with(|restoring| restoring.set(true));
                    // SAFETY: `window` is the box being activated.
                    unsafe {
                        ShowWindow(window, SW_RESTORE);
                    }
                    RESTORING.with(|restoring| restoring.set(false));
                    let _ = writeln!(std::io::stderr(), "box-fit: restored from minimised");
                }
                let fitted = fits(window);
                remember(seen().after(fitted));
                if !fitted {
                    // SAFETY: `window` is the box being activated; Cancel is a
                    // button every box this module guards has.
                    unsafe {
                        PostMessageW(window, WM_COMMAND, IDCANCEL as WPARAM, 0);
                    }
                }
            }
        }
        // SAFETY: passing the hook's own arguments on, with no hook handle,
        // is what the documentation prescribes.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }
}"#;

/// Every `cfg` in box_fit.rs: the inner attribute, the two Windows items, the
/// test module and its two Windows-only tests (the box's owner, and the hook
/// leaving it unmeasured). The last entry
/// counts the bare text `cfg`.
const BOX_FIT_CFG_CENSUS: [(&str, usize); 4] = [
    (
        "#![cfg_attr(all(not(windows), not(test)), allow(dead_code))]",
        1,
    ),
    ("#[cfg(windows)]", 4),
    ("#[cfg(test)]", 1),
    ("cfg", 6),
];

fn box_fit_problems(source: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (pin, expected) in [(BOX_FIT_GUARDED, 1), (BOX_FIT_HOOK, 1)]
        .iter()
        .chain(BOX_FIT_CFG_CENSUS.iter())
    {
        if source.matches(pin).count() != *expected {
            problems.push(format!("expected {expected} of `{pin}`"));
        }
    }
    problems
}

fn replace_last(source: &str, from: &str, to: &str) -> String {
    let at = source.rfind(from).expect("the text to replace is there");
    format!("{}{to}{}", &source[..at], &source[at + from.len()..])
}

#[test]
fn the_fit_check_that_guards_both_windows_dialogs_is_pinned() {
    let source = read("src-tauri/src/tally/box_fit.rs");
    assert_eq!(box_fit_problems(&source), Vec::<String>::new());
    for broken in [
        // The process is not made DPI-aware, or the check passes anyway, so
        // the rectangle and the work area may be read in different units.
        source.replacen("if !windows_hook::make_dpi_aware() {", "if false {", 1),
        source.replacen("same(get(), PER_MONITOR_AWARE_V2 as *mut c_void) != 0", "true", 1),
        source.replacen("set(PER_MONITOR_AWARE_V2 as *mut c_void);", "", 1),
        source.replacen("if set.is_null() || get.is_null() || same.is_null() {\n            return false;", "if set.is_null() || get.is_null() || same.is_null() {\n            return true;", 1),
        // The helper takes the foreground back again and again, so a person
        // who moves to another window is pulled away from it.
        source.replacen("                raise(window);\n                return;", "                raise(window);", 1),
        // The helper that brings the box to the front is not started.
        source.replacen("let front = windows_hook::Front::start();", "", 1),
        // A box never measured, or a box that did not fit, returns a result
        // instead of ending the process.
        source.replacen("Outcome::Unavailable => std::process::exit(0),", "Outcome::Unavailable => result,", 1),
        source.replacen("Outcome::DoesNotFit => std::process::exit(DOES_NOT_FIT_EXIT),", "Outcome::DoesNotFit => result,", 1),
        source.replacen("Outcome::Answered(result) => result,", "Outcome::Answered(_) => 6,", 1),
        // No hook: the box is shown unmeasured, or the answer is made up.
        source.replacen("        std::process::exit(0);\n    };\n    let front", "        return show();\n    };\n    let front", 1),
        source.replacen("    let result = show(\n", "    let result = 6;\n    let _ = show(\n", 1),
        source.replacen("let seen = windows_hook::seen();", "let seen = Seen::Fits;", 1),
        // The measurement always finds a fit, or never cancels.
        source.replacen("rect.is_wholly_inside(work));", "true);", 1),
        source.replacen("if !fitted {", "if false {", 1),
        source.replacen("remember(seen().after(fitted));", "remember(Seen::Fits);", 1),
        // The iconic box is not restored, restoration happens after measurement,
        // or every box is restored rather than only an iconic one (#2569).
        source.replacen("                        ShowWindow(window, SW_RESTORE);\n", "", 1),
        source.replacen(
            "                if needs_restore(iconic) {\n                    RESTORING.with(|restoring| restoring.set(true));\n                    // SAFETY: `window` is the box being activated.\n                    unsafe {\n                        ShowWindow(window, SW_RESTORE);\n                    }\n                    RESTORING.with(|restoring| restoring.set(false));\n                    let _ = writeln!(std::io::stderr(), \"box-fit: restored from minimised\");\n                }\n                let fitted = fits(window);",
            "                let fitted = fits(window);\n                if needs_restore(iconic) {\n                    RESTORING.with(|restoring| restoring.set(true));\n                    // SAFETY: `window` is the box being activated.\n                    unsafe {\n                        ShowWindow(window, SW_RESTORE);\n                    }\n                    RESTORING.with(|restoring| restoring.set(false));\n                    let _ = writeln!(std::io::stderr(), \"box-fit: restored from minimised\");\n                }",
            1,
        ),
        source.replacen("if needs_restore(iconic) {", "if true {", 1),
        // The hook measures the box's hidden owner again, so an owner Windows
        // activates as the box closes refuses the answer just given (#1780).
        source.replacen(" && wparam as HWND != OWNER.with(Cell::get) {", " {", 1),
        source.replacen("            OWNER.with(|owner| owner.set(window));\n", "", 1),
        source.replacen("let fitted = measured.is_some_and(", "let fitted = measured.is_none() || measured.is_some_and(", 1),
        source.replacen("== 0 {\n            return None;", "== 0 {\n            return Some((Rect { left: 0, top: 0, right: 1, bottom: 1 }, Rect { left: 0, top: 0, right: 2, bottom: 2 }));", 1),
        // The guard made non-Windows beside a Windows twin that approves.
        source.replacen(
            "#[cfg(windows)]\npub(crate) fn guarded",
            "#[cfg(not(windows))]\npub(crate) fn guarded",
            1,
        ),
        format!("{source}\n#[cfg(windows)]\npub(crate) fn guarded_twin(show: impl FnOnce() -> i32) -> i32 {{\n    show()\n}}\n"),
        format!("{source}\n#[cfg_attr(windows, allow(unused))]\nfn extra() {{}}\n"),
    ] {
        assert_ne!(broken, source);
        assert!(!box_fit_problems(&broken).is_empty());
    }
}

const CONFIRM_MASTERS_WITH: &str = r#"async fn confirm_masters_with(
    executable: &std::path::Path,
    count: VoucherCount,
    preview: &str,
) -> Result<(), MastersDialogRefusal> {
    if preview.len() > MAX_PREVIEW_BYTES {
        return Err(MastersDialogRefusal::TooLarge);
    }
    match nonce_bound_dialog(
        executable,
        "--confirm-masters",
        MASTERS_TOKEN_PREFIX,
        count,
        preview,
    )
    .await
    {
        // A box that did not fit the screen is a refusal whatever else the
        // child printed, as for the post's box (#1832).
        Ok(answer) if answer.box_did_not_fit => Err(MastersDialogRefusal::TooLarge),
        Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),
        // A person's decline is no token and exit 1. A clean exit without the
        // token is an executable that is not this dialog.
        Ok(answer) if answer.exited_cleanly => Err(MastersDialogRefusal::Unavailable),
        Ok(_) => Err(MastersDialogRefusal::Declined),
        Err(DialogFailure::Unavailable) => Err(MastersDialogRefusal::Unavailable),
        Err(DialogFailure::TimedOut) => Err(MastersDialogRefusal::TimedOut),
    }
}"#;

const STOCK_ITEM_WORDS: &str = r#"fn stock_item_words(count: VoucherCount) -> Option<(String, String)> {
    match count.batch() {
        None => Some((STOCK_ITEM_TITLE.into(), STOCK_ITEM_BUTTON.into())),
        Some(_) => None,
    }
}"#;

const CONFIRM_STOCK_ITEM_DIALOG: &str = r#"async fn confirm_stock_item_dialog(preview: &str) -> Result<(), StockItemDialogRefusal> {
    let executable = std::env::current_exe().map_err(|_| StockItemDialogRefusal::Unavailable)?;
    let shown = displayed_text(Shown::StockItem, ONE_STOCK_ITEM, preview);
    confirm_stock_item_with(&executable, &shown).await
}"#;

const CONFIRM_STOCK_ITEM_WITH: &str = r#"async fn confirm_stock_item_with(
    executable: &std::path::Path,
    preview: &str,
) -> Result<(), StockItemDialogRefusal> {
    if preview.len() > MAX_PREVIEW_BYTES {
        return Err(StockItemDialogRefusal::TooLarge);
    }
    match nonce_bound_dialog(
        executable,
        "--confirm-stock-item",
        STOCK_ITEM_TOKEN_PREFIX,
        ONE_STOCK_ITEM,
        preview,
    )
    .await
    {
        // A box that did not fit the screen is a refusal whatever else the
        // child printed, as for the ledger's box.
        Ok(answer) if answer.box_did_not_fit => Err(StockItemDialogRefusal::TooLarge),
        Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),
        // A person's decline is no token and exit 1. A clean exit without the
        // token is an executable that is not this dialog.
        Ok(answer) if answer.exited_cleanly => Err(StockItemDialogRefusal::Unavailable),
        Ok(_) => Err(StockItemDialogRefusal::Declined),
        Err(DialogFailure::Unavailable) => Err(StockItemDialogRefusal::Unavailable),
        Err(DialogFailure::TimedOut) => Err(StockItemDialogRefusal::TimedOut),
    }
}"#;

const DIALOG_ANSWER_PINS: [(&str, usize); 72] = [
    ("const POST_LABEL: &str = \"Post voucher\";", 1),
    (
        "pub(crate) const REVIEW_BUTTON: &str = \"I reviewed it\";",
        1,
    ),
    (POST_DIALOG, 1),
    (POST_WORDS, 1),
    (POST_QUESTION, 1),
    (REVIEW_TITLE, 1),
    (REVIEW_QUESTION, 1),
    (ANSWER_EFFECT, 1),
    (ANSWER_TEXT, 1),
    (ANSWER_TEXT_WINDOWS, 1),
    (DISPLAYED_TEXT, 1),
    // The Mac alert's measured check, with which each Mac dialog ends its child
    // unshown when its text would run past the screen (#1780, option (c2)): where
    // its top is taken to sit, the comparison, and the exit. Its figures are the
    // lab rows', so they are not pinned here; the five calls are in the dialogs'
    // own pins.
    (MAC_ALERT_CHECK, 1),
    (MAC_ALERT_FITS, 1),
    (MAC_ALERT_EXIT, 1),
    (MAC_ALERT_EVERY_SCREEN, 1),
    (MAC_ALERT_TEXT_HEIGHT, 1),
    (MAC_ALERT_SCREENS, 1),
    (
        "#[cfg(not(windows))]\nconst ALERT_TEXT_WIDTH: f64 = 402.0;",
        1,
    ),
    (FITS_THE_BOX, 1),
    (POST_DIALOG_WINDOWS, 1),
    (REVIEW_ACK_DIALOG, 1),
    (REVIEW_ACK_DIALOG_WINDOWS, 1),
    (
        "async fn confirm(count: VoucherCount, preview: &str) -> Result<(), PostDialogRefusal> {
    let executable = std::env::current_exe().map_err(|_| PostDialogRefusal::Unavailable)?;
    let shown = displayed_text(Shown::Post, count, preview);
    if !fits_the_box(Shown::Post, count, &shown) {
        return Err(PostDialogRefusal::TooLarge);
    }
    confirm_with(&executable, count, &shown).await
}",
        1,
    ),
    (
        "async fn confirm_review(
    kind: ReviewKind,
    count: VoucherCount,
    preview: &str,
) -> Result<(), ReviewDialogRefusal> {
    let executable = std::env::current_exe().map_err(|_| ReviewDialogRefusal::Unavailable)?;
    let shown = displayed_text(kind.shown(), count, preview);
    if !fits_the_box(kind.shown(), count, &shown) {
        return Err(ReviewDialogRefusal::TooLarge);
    }
    confirm_review_with(&executable, kind, count, &shown).await
}",
        1,
    ),
    (CONFIRM_WITH, 1),
    (CONFIRM_REVIEW_WITH, 1),
    // The child's "my box did not fit the screen" exit status is read as
    // that and nothing else (#1832).
    (
        "box_did_not_fit: status.code() == Some(super::box_fit::DOES_NOT_FIT_EXIT),",
        1,
    ),
    ("pub(crate) const REVIEW_BUTTON: &str = \"Yes\";", 1),
    // The ledger dialog: its words, the words by count, its one-item count,
    // both native dialogs, and the two functions that ask it and decide from
    // the child's answer.
    (
        "const MASTERS_TITLE: &str = \"ComplyEaze Bridge — create one ledger?\";",
        1,
    ),
    (
        r#"fn masters_words(count: VoucherCount) -> Option<(String, String)> {
    match count.batch() {
        None => Some((MASTERS_TITLE.into(), "Create ledger".into())),
        Some(count) if count.get() <= MAX_LEDGERS_PER_BATCH => Some((
            format!("ComplyEaze Bridge — create {count} ledgers?"),
            format!("Create {count} ledgers"),
        )),
        Some(_) => None,
    }
}"#,
        1,
    ),
    (
        "const ONE_ITEM: VoucherCount = VoucherCount(NonZeroUsize::MIN);",
        1,
    ),
    // The ledger dialog is asked about the batch's own count (#690).
    (
        "let count = VoucherCount::new(batch.len()).ok_or(MastersDialogRefusal::RequestInvalid)?;",
        1,
    ),
    (MASTERS_DIALOG, 1),
    (MASTERS_DIALOG_WINDOWS, 1),
    (
        r#"async fn confirm_masters_dialog(preview: MastersPrompt<'_>) -> Result<(), MastersDialogRefusal> {
    let executable = std::env::current_exe().map_err(|_| MastersDialogRefusal::Unavailable)?;
    let shown = displayed_text(Shown::Masters, preview.count, preview.text);
    confirm_masters_with(&executable, preview.count, &shown).await
}"#,
        1,
    ),
    (CONFIRM_MASTERS_WITH, 1),
    (
        "const STOCK_ITEM_TOKEN_PREFIX: &str = \"bridge-create-stock-item:\";",
        1,
    ),
    (
        "const STOCK_ITEM_TITLE: &str = \"ComplyEaze Bridge — create one stock item?\";",
        1,
    ),
    ("const STOCK_ITEM_BUTTON: &str = \"Create stock item\";", 1),
    (
        "const ONE_STOCK_ITEM: VoucherCount = VoucherCount(NonZeroUsize::MIN);",
        1,
    ),
    (STOCK_ITEM_WORDS, 1),
    (STOCK_ITEM_DIALOG, 1),
    (STOCK_ITEM_DIALOG_WINDOWS, 1),
    (CONFIRM_STOCK_ITEM_DIALOG, 1),
    (CONFIRM_STOCK_ITEM_WITH, 1),
    ("const RELEASE_BUTTON: &str = \"Release the stop\";", 1),
    ("const SETTLE_BUTTON: &str = \"Close the batch\";", 1),
    ("const RELEASE_ROWS_BUTTON: &str = \"Release the rows\";", 1),
    // Each token's value, so no two modes can share one (#1828).
    (
        "const REVIEW_TOKEN_PREFIX: &str = \"bridge-review-acknowledged:\";",
        1,
    ),
    (
        "const POST_TOKEN_PREFIX: &str = \"bridge-post-approved:\";",
        1,
    ),
    (
        "const RELEASE_TOKEN_PREFIX: &str = \"bridge-stop-release-acknowledged:\";",
        1,
    ),
    (
        "const MASTERS_TOKEN_PREFIX: &str = \"bridge-create-ledger:\";",
        1,
    ),
    (
        "const SETTLE_TOKEN_PREFIX: &str = \"bridge-batch-settle-acknowledged:\";",
        1,
    ),
    (
        "const RELEASE_ROWS_TOKEN_PREFIX: &str = \"bridge-row-release-acknowledged:\";",
        1,
    ),
    (RELEASE_TITLE, 1),
    (RELEASE_QUESTION, 1),
    (RELEASE_ACK_DIALOG, 1),
    (RELEASE_ACK_DIALOG_WINDOWS, 1),
    (SETTLE_TITLE, 1),
    (SETTLE_QUESTION, 1),
    (SETTLE_ACK_DIALOG, 1),
    (SETTLE_ACK_DIALOG_WINDOWS, 1),
    (RELEASE_ROWS_TITLE, 1),
    (RELEASE_ROWS_QUESTION, 1),
    (RELEASE_ROWS_ACK_DIALOG, 1),
    (RELEASE_ROWS_ACK_DIALOG_WINDOWS, 1),
    (REVIEW_KIND_CHILD, 1),
    // Each held dialog stamps its own dialog's refusal, and a task that ended
    // without an answer is refused as unavailable (#1942).
    (
        "                .await
                .map_err(DialogRefusal::Post)
            },
            on_box_did_not_fit,",
        1,
    ),
    (
        "                ApprovedImport::confirm_masters(batch, &company, &preview, company_marks_request)
                    .await
                    .map_err(DialogRefusal::Masters)
            },
            None,",
        1,
    ),
    (
        "    pub(crate) const ENDED_UNANSWERED: Self = Self::Post(PostDialogRefusal::Unavailable);",
        1,
    ),
    (
        "Ok(Err(_)) => Ok((Err(DialogRefusal::ENDED_UNANSWERED), Answered::now(false))),",
        1,
    ),
    (
        "None if finished => Some(DialogRefusal::ENDED_UNANSWERED),",
        1,
    ),
];

/// Every `cfg` in approved_import.rs, by form. The last entry counts the
/// bare text `cfg`, so a `cfg_attr`, a `cfg!`, or a combined predicate such as
/// `cfg(any(…))` is caught too.
const CFG_CENSUS: [(&str, usize); 6] = [
    // #725 added one of each seam arm for the dialog task's scope, and the
    // non-test arm's identity function. The one-ledger dialog added one of
    // each arm of its own.
    // #1780 added one more, the test-only accessor for what a review shows.
    // The ledger batch made the one-item count test-only (#690).
    // The stock-item dialog (#1381) added one test seam arm and one accessor.
    ("#[cfg(test)]", 11),
    // The stock-item dialog (#1381) added one non-test seam arm.
    ("#[cfg(not(test))]", 6),
    // #702 ran the parent's seven unix-only test items on every platform.
    ("#[cfg(unix)]", 0),
    // The one-ledger dialog added one Windows dialog, one non-Windows dialog
    // and the non-Windows button; #1780's follow-up, the Mac one-line answer
    // text test. #1828: the release window's question and box on Windows, and
    // its title, dialog and button on a Mac. #1709: the same for the settle
    // window, and #1038 for the row release window. The ledger batch moved the
    // Mac ledger button into the count's words, used on both systems (#690).
    // The stock-item dialog (#1381) added one Windows box.
    ("#[cfg(windows)]", 15),
    // #1780's Mac check (c2): the seven measured figures, the screen span,
    // where the top sits, the comparison, the fit on every screen, the child's
    // exit and their two tests;
    // and four `cfg(target_os = "macos")` items (the text's height, the screens,
    // the two together, and the height's test) with one other-platform arm.
    // The stock-item dialog (#1381) added one non-Windows box.
    ("#[cfg(not(windows))]", 34),
    // The stock-item dialog (#1381) added five bare-text occurrences.
    ("cfg", 72),
];

fn dialog_answer_problems(source: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (pin, expected) in DIALOG_ANSWER_PINS.iter().chain(CFG_CENSUS.iter()) {
        if source.matches(pin).count() != *expected {
            problems.push(format!("expected {expected} of `{pin}`"));
        }
    }
    problems
}

/// A dialog function rewritten to compute its comparison and then return
/// `true` whatever the person chose.
fn discard_answer(dialog: &str) -> String {
    let discarded = if dialog.contains("rfd::MessageDialog::new()") {
        dialog.replacen(
            "    rfd::MessageDialog::new()",
            "    let _ = rfd::MessageDialog::new()",
            1,
        )
    } else {
        dialog.replacen(
            "    answer == IDYES\n}",
            "    let _ = answer == IDYES;\n    true\n}",
            1,
        )
    };
    let discarded = if discarded.ends_with(")\n}") || discarded.ends_with("))\n}") {
        format!("{};\n    true\n}}", discarded.trim_end_matches("\n}"))
    } else {
        discarded.replacen(
            ") == IDYES\n    }\n}",
            ") == IDYES;\n        true\n    }\n}",
            1,
        )
    };
    assert_ne!(discarded, dialog);
    discarded
}

/// What each dialog refusal is reported as, verbatim, in
/// `src/agent_failure_code.rs`: the dialogs return a refusal and hold no text
/// (#1942). The first is the code itself, and the second the macro that turns
/// a declared code into its text.
const REFUSAL_CODE_PINS: [&str; 13] = [
    r#"pub(crate) struct FailureCode(&'static str);

impl FailureCode {
    pub(crate) fn as_str(self) -> &'static str {
        self.0
    }
}"#,
    r#"macro_rules! failure_codes {
    (
        $(#[$meta:meta])*
        pub(crate) enum $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident = $code:literal,)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            /// Every variant, for the test that pins each one's string.
            #[cfg(test)]
            pub(crate) const ALL: &'static [$name] = &[$($name::$variant,)+];

            pub(crate) const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $code,)+
                }
            }
        }

        impl From<$name> for FailureCode {
            fn from(code: $name) -> Self {
                FailureCode(code.as_str())
            }
        }

        impl From<$name> for super::ToolFailure {
            fn from(code: $name) -> Self {
                FailureCode::from(code).into()
            }
        }
    };
}"#,
    r#"    pub(crate) enum PostDialogCode {
        /// The person declined, or closed the box.
        Declined = "import_approval_declined",
        /// No dialog could be asked, or it ended without an answer.
        Unavailable = "import_approval_unavailable",
        /// The dialog did not answer in time.
        TimedOut = "import_approval_timed_out",
    }"#,
    r#"    pub(crate) enum ReviewDialogCode {
        /// The person declined, or closed the box.
        Declined = "ack_review_declined",
        /// No dialog could be asked, or it ended without an answer.
        Unavailable = "ack_review_unavailable",
        /// The dialog did not answer in time.
        TimedOut = "ack_review_timed_out",
    }"#,
    r#"    pub(crate) enum MasterDialogCode {
        /// The person declined, or closed the box.
        Declined = "master_approval_declined",
        /// No dialog could be asked, or it ended without an answer.
        Unavailable = "master_approval_unavailable",
        /// The dialog did not answer in time.
        TimedOut = "master_approval_timed_out",
        /// The create request could not be built, so no dialog was asked.
        RequestInvalid = "master_request_invalid",
    }"#,
    r#"impl From<PostDialogRefusal> for FailureCode {
    fn from(refusal: PostDialogRefusal) -> Self {
        match refusal {
            PostDialogRefusal::Declined => PostDialogCode::Declined.into(),
            PostDialogRefusal::Unavailable => PostDialogCode::Unavailable.into(),
            PostDialogRefusal::TimedOut => PostDialogCode::TimedOut.into(),
            PostDialogRefusal::TooLarge => ImportPostCode::ReviewTooLarge.into(),
            PostDialogRefusal::DateInvalid => VoucherReadCode::DateInvalid.into(),
        }
    }
}"#,
    r#"impl From<ReviewDialogRefusal> for FailureCode {
    fn from(refusal: ReviewDialogRefusal) -> Self {
        match refusal {
            ReviewDialogRefusal::Declined => ReviewDialogCode::Declined.into(),
            ReviewDialogRefusal::Unavailable => ReviewDialogCode::Unavailable.into(),
            ReviewDialogRefusal::TimedOut => ReviewDialogCode::TimedOut.into(),
            ReviewDialogRefusal::TooLarge => ImportAckCode::ReviewTooLarge.into(),
        }
    }
}"#,
    r#"impl From<MastersDialogRefusal> for FailureCode {
    fn from(refusal: MastersDialogRefusal) -> Self {
        match refusal {
            MastersDialogRefusal::Declined => MasterDialogCode::Declined.into(),
            MastersDialogRefusal::Unavailable => MasterDialogCode::Unavailable.into(),
            MastersDialogRefusal::TimedOut => MasterDialogCode::TimedOut.into(),
            MastersDialogRefusal::TooLarge => StockItemCreateCode::ReviewTooLarge.into(),
            MastersDialogRefusal::RequestInvalid => MasterDialogCode::RequestInvalid.into(),
        }
    }
}"#,
    r#"impl From<StockItemDialogRefusal> for FailureCode {
    fn from(refusal: StockItemDialogRefusal) -> Self {
        match refusal {
            StockItemDialogRefusal::Declined => MasterDialogCode::Declined.into(),
            StockItemDialogRefusal::Unavailable => MasterDialogCode::Unavailable.into(),
            StockItemDialogRefusal::TimedOut => MasterDialogCode::TimedOut.into(),
            StockItemDialogRefusal::TooLarge => StockItemCreateCode::ReviewTooLarge.into(),
        }
    }
}"#,
    r#"impl From<DialogRefusal> for FailureCode {
    fn from(refusal: DialogRefusal) -> Self {
        match refusal {
            DialogRefusal::Post(refusal) => refusal.into(),
            DialogRefusal::Masters(refusal) => refusal.into(),
            DialogRefusal::StockItem(refusal) => refusal.into(),
        }
    }
}"#,
    r#"impl From<DialogRefusal> for super::ToolFailure {
    fn from(refusal: DialogRefusal) -> Self {
        FailureCode::from(refusal).into()
    }
}"#,
    r#"impl From<PostDialogRefusal> for super::ToolFailure {
    fn from(refusal: PostDialogRefusal) -> Self {
        FailureCode::from(refusal).into()
    }
}"#,
    r#"impl From<ReviewDialogRefusal> for super::ToolFailure {
    fn from(refusal: ReviewDialogRefusal) -> Self {
        FailureCode::from(refusal).into()
    }
}"#,
];

/// The texts those matches take from enums that other refusals share, each
/// with the enum that declares it.
const SHARED_REFUSAL_TEXTS: [(&str, &str); 4] = [
    (
        "ImportPostCode",
        r#"ReviewTooLarge = "import_review_too_large","#,
    ),
    (
        "ImportAckCode",
        r#"ReviewTooLarge = "ack_review_too_large","#,
    ),
    (
        "StockItemCreateCode",
        r#"ReviewTooLarge = "master_review_too_large","#,
    ),
    (
        "VoucherReadCode",
        r#"DateInvalid = "voucher_date_invalid","#,
    ),
];

/// How often each thing the pins hold may be declared at all. A second one,
/// under a `cfg`, would let the shipped app report a refusal that no test sees;
/// so would an attribute that takes the pinned one out of the shipped app.
const REFUSAL_CODE_DECLARATIONS: [(&str, usize); 9] = [
    ("macro_rules! failure_codes", 1),
    // Five into a code, three into a tool's answer.
    ("DialogRefusal> for ", 8),
    ("enum PostDialogCode ", 1),
    ("enum ReviewDialogCode ", 1),
    ("enum MasterDialogCode ", 1),
    ("enum ImportPostCode ", 1),
    ("enum ImportAckCode ", 1),
    ("enum StockItemCreateCode ", 1),
    ("enum VoucherReadCode ", 1),
];

/// Every `cfg` in agent_failure_code.rs, by form, as `CFG_CENSUS` is for the
/// dialogs. A code the tests see and the shipped app does not needs one more,
/// wherever it is put. The last entry counts the bare text.
const REFUSAL_CODE_CFGS: [(&str, usize); 5] = [
    // The macro's list of variants, and the module of tests.
    ("#[cfg(test)]", 2),
    ("#[cfg(feature = \"lab-writes\")]", 3),
    ("#[cfg_attr(not(unix), allow(dead_code))]", 3),
    ("#[cfg_attr(not(test), allow(dead_code))]", 2),
    ("cfg", 10),
];

fn refusal_code_problems(source: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let pins = REFUSAL_CODE_PINS.iter().map(|pin| (*pin, 1));
    let counts = pins
        .chain(REFUSAL_CODE_DECLARATIONS)
        .chain(REFUSAL_CODE_CFGS);
    for (text, expected) in counts {
        if source.matches(text).count() != expected {
            problems.push(format!("expected {expected} of `{text}`"));
        }
    }
    for (declaration, _) in REFUSAL_CODE_DECLARATIONS {
        for (at, _) in source.match_indices(declaration) {
            // The line that ends the item before, past any comment.
            let line = source[..at].rfind('\n').unwrap_or(0);
            let above = (source[..line].lines().rev())
                .map(str::trim)
                .find(|line| {
                    !line.is_empty() && !line.starts_with("//") && *line != "failure_codes! {"
                })
                .unwrap_or_default();
            if above != "}" && !above.ends_with(';') {
                problems.push(format!("`{above}` is on `{declaration}`"));
            }
        }
    }
    for (name, text) in SHARED_REFUSAL_TEXTS {
        let declared = (source.split_once(&format!("enum {name} {{")))
            .and_then(|(_, rest)| rest.split_once("\n    }"))
            .map_or("", |(body, _)| body);
        if declared.matches(text).count() != 1 {
            problems.push(format!("expected `{text}` in `{name}`"));
        }
    }
    problems
}

fn names_an_attribute(source: &str) -> bool {
    let problems = refusal_code_problems(source);
    problems.iter().any(|problem| problem.contains("` is on `"))
}

/// A refusal reported as another one tells the model something the person did
/// not do, such as a decline read as a dialog that never opened.
#[test]
fn each_dialog_refusal_is_reported_as_its_own_code() {
    let source = read("src-tauri/src/agent_failure_code.rs");
    assert_eq!(refusal_code_problems(&source), Vec::<String>::new());
    for (from, to) in [
        // A decline and a dialog that could not be asked, swapped for each dialog.
        ("PostDialogRefusal::Declined => PostDialogCode::Declined", "PostDialogRefusal::Declined => PostDialogCode::Unavailable"),
        ("PostDialogRefusal::Unavailable => PostDialogCode::Unavailable", "PostDialogRefusal::Unavailable => PostDialogCode::Declined"),
        ("ReviewDialogRefusal::Declined => ReviewDialogCode::Declined", "ReviewDialogRefusal::Declined => ReviewDialogCode::Unavailable"),
        ("MastersDialogRefusal::Declined => MasterDialogCode::Declined", "MastersDialogRefusal::Declined => MasterDialogCode::Unavailable"),
        // A stock-item refusal reported as a post's, or its timeout as a decline.
        ("StockItemDialogRefusal::Declined => MasterDialogCode::Declined", "StockItemDialogRefusal::Declined => PostDialogCode::Declined"),
        ("StockItemDialogRefusal::TimedOut => MasterDialogCode::TimedOut", "StockItemDialogRefusal::TimedOut => MasterDialogCode::Declined"),
        // A box too large for the screen reported as another dialog's.
        ("PostDialogRefusal::TooLarge => ImportPostCode::ReviewTooLarge", "PostDialogRefusal::TooLarge => ImportAckCode::ReviewTooLarge"),
        // One arm that answers for all the rest.
        ("DialogRefusal::Masters(refusal) => refusal.into(),", "DialogRefusal::Masters(_) => PostDialogCode::Unavailable.into(),"),
        // A text changed where it is declared.
        ("Declined = \"import_approval_declined\"", "Declined = \"import_approval_refused\""),
        ("Unavailable = \"ack_review_unavailable\"", "Unavailable = \"import_approval_unavailable\""),
        ("ReviewTooLarge = \"import_review_too_large\"", "ReviewTooLarge = \"ack_review_too_large\""),
        ("ReviewTooLarge = \"ack_review_too_large\"", "ReviewTooLarge = \"import_review_too_large\""),
        ("ReviewTooLarge = \"master_review_too_large\"", "ReviewTooLarge = \"import_review_too_large\""),
        ("DateInvalid = \"voucher_date_invalid\"", "DateInvalid = \"import_approval_declined\""),
        ("RequestInvalid = \"master_request_invalid\"", "RequestInvalid = \"master_approval_unavailable\""),
        // The macro gives every code one text.
        ("FailureCode(code.as_str())", "FailureCode(\"refused\")"),
        // The route to the tool's answer drops which refusal it was.
        ("fn from(refusal: ReviewDialogRefusal) -> Self {\n        FailureCode::from(refusal).into()", "fn from(_: ReviewDialogRefusal) -> Self {\n        FailureCode::from(ReviewDialogRefusal::Unavailable).into()"),
    ] {
        assert_eq!(source.matches(from).count(), 1, "the edit starts once: {from}");
        let broken = source.replacen(from, to, 1);
        assert!(!refusal_code_problems(&broken).is_empty(), "{to}");
    }
    // The pinned text stays, and the shipped app uses another one.
    for (pinned, from, to) in [
        (
            "impl From<PostDialogRefusal> for FailureCode {",
            "PostDialogCode::Declined",
            "PostDialogCode::Unavailable",
        ),
        (
            "impl From<ReviewDialogRefusal> for super::ToolFailure {",
            "FailureCode::from(refusal)",
            "FailureCode::from(ReviewDialogCode::Unavailable)",
        ),
        (
            "macro_rules! failure_codes {",
            "FailureCode(code.as_str())",
            "FailureCode(\"refused\")",
        ),
    ] {
        let start = source.find(pinned).expect(pinned);
        let length = source[start..].find("\n}\n").expect("its end") + 3;
        let item = &source[start..start + length];
        assert!(item.contains(from), "{from}");
        let broken = format!(
            "{}#[cfg(not(test))]\n{}\n#[cfg(test)]\n{}",
            &source[..start],
            item.replace(from, to),
            &source[start..]
        );
        assert!(!refusal_code_problems(&broken).is_empty(), "{pinned}");
        // The shipped app's own is in another file, so nothing here repeats.
        let hidden = format!("{}#[cfg(test)]\n{}", &source[..start], &source[start..]);
        assert!(names_an_attribute(&hidden), "{pinned}");
    }
    let hidden = source.replacen(
        "failure_codes! {\n    /// The refusals the ledger dialog and",
        "#[cfg(test)]\nfailure_codes! {\n    /// The refusals the ledger dialog and",
        1,
    );
    assert!(names_an_attribute(&hidden), "one enum");
    // A text only the tests see: in the code itself, on the pinned item's own
    // line, or in a second copy that names the refusal another way.
    let post = "impl From<PostDialogRefusal> for FailureCode {";
    for (from, to) in [
        (
            "        self.0\n",
            "        if cfg!(test) { self.0 } else { \"refused\" }\n".to_owned(),
        ),
        (post, format!("#[cfg(test)] {post}")),
        (
            "macro_rules! failure_codes {",
            "#[cfg(not(test))]\nmod shipped {}\nmacro_rules! failure_codes {".to_owned(),
        ),
    ] {
        assert_eq!(
            source.matches(from).count(),
            1,
            "the edit starts once: {from}"
        );
        let broken = source.replacen(from, &to, 1);
        let problems = refusal_code_problems(&broken);
        assert!(
            problems.contains(&"expected 10 of `cfg`".to_owned()),
            "{to}"
        );
    }
    // Two enums that share a variant name swap its text.
    let (post, ack) = ("\"import_review_too_large\"", "\"ack_review_too_large\"");
    let swapped = (source.replace(post, "\"\"").replace(ack, post)).replace("\"\"", ack);
    assert_eq!(swapped.matches(post).count(), 1);
    assert_eq!(refusal_code_problems(&swapped).len(), 2, "both are named");
}

#[test]
fn each_dialog_answers_only_on_its_positive_button() {
    let source = read("src-tauri/src/tally/approved_import.rs");
    assert_eq!(dialog_answer_problems(&source), Vec::<String>::new());
    for broken in [
        source.replacen(
            "== rfd::MessageDialogResult::Custom(button)",
            "!= rfd::MessageDialogResult::Custom(button)",
            1,
        ),
        source.replacen(
            "== rfd::MessageDialogResult::Custom(REVIEW_BUTTON.into())",
            "!= rfd::MessageDialogResult::Custom(REVIEW_BUTTON.into())",
            1,
        ),
        source.replacen("answer == IDYES", "answer != IDNO", 1),
        source.replacen(
            REVIEW_ACK_DIALOG_WINDOWS,
            &REVIEW_ACK_DIALOG_WINDOWS.replace("MB_DEFBUTTON2", "MB_DEFBUTTON1"),
            1,
        ),
        // The parent shows the preview without the answer text, or shows the
        // release with the review's words (#1780).
        source.replacen(
            "displayed_text(Shown::Post, count, preview)",
            "preview.to_string()",
            1,
        ),
        source.replacen(
            "let shown = displayed_text(kind.shown(), count, preview);",
            "let shown = displayed_text(Shown::Review, count, preview);",
            1,
        ),
        source.replacen("let (extra_lines, extra_chars) = answer_reserve();", "let (extra_lines, extra_chars) = (0, 0);", 1),
        // A Mac dialog stops measuring its alert, or the measure drops the
        // lowest top, the slack or the visible bottom, shows an alert it could
        // not measure, or ends the child with a status the parent does not read
        // as a box that did not fit (#1780, option (c2)).
        source.replacen("    exit_unless_the_alert_fits(preview);\n", "", 1),
        replace_last(&source, "    exit_unless_the_alert_fits(preview);\n", ""),
        source.replacen(
            "fn show_review(count: VoucherCount, preview: &str) -> bool {\n    exit_unless_the_alert_fits(preview);\n",
            "fn show_review(count: VoucherCount, preview: &str) -> bool {\n",
            1,
        ),
        source.replacen(
            "fn show_release_acknowledgement(_count: VoucherCount, preview: &str) -> bool {\n    exit_unless_the_alert_fits(preview);\n",
            "fn show_release_acknowledgement(_count: VoucherCount, preview: &str) -> bool {\n",
            1,
        ),
        source.replacen(
            "fn show_settle_acknowledgement(_count: VoucherCount, preview: &str) -> bool {\n    exit_unless_the_alert_fits(preview);\n",
            "fn show_settle_acknowledgement(_count: VoucherCount, preview: &str) -> bool {\n",
            1,
        ),
        source.replacen(
            "fn show_release_rows_acknowledgement(_count: VoucherCount, preview: &str) -> bool {\n    exit_unless_the_alert_fits(preview);\n",
            "fn show_release_rows_acknowledgement(_count: VoucherCount, preview: &str) -> bool {\n",
            1,
        ),
        source.replacen("        .max(screen.height * ALERT_TOP_SHARE_OF_HEIGHT)\n", "", 1),
        source.replacen(" + ALERT_SLACK <= screen.visible_bottom", " <= screen.visible_bottom", 1),
        source.replacen("<= screen.visible_bottom", "<= screen.height", 1),
        source.replacen("        None => std::process::exit(0),", "        None => {}", 1),
        // The check passes on any one screen, lets an empty list of screens
        // through, reads only the first, takes the column as wide as Part A's
        // A4e disproved, or measures no text.
        source.replacen(".all(|screen| alert_fits(text_height, *screen))", ".any(|screen| alert_fits(text_height, *screen))", 1),
        // Equivalent in production, as `alert_screens` never gives an empty list;
        // the guard is pinned as a defence.
        source.replacen("    !screens.is_empty()\n        && screens", "    screens", 1),
        source.replacen("(!screens.is_empty()).then_some(screens)", "Some(screens.into_iter().take(1).collect())", 1),
        source.replacen("const ALERT_TEXT_WIDTH: f64 = 402.0;", "const ALERT_TEXT_WIDTH: f64 = 406.0;", 1),
        source.replacen("    rect.size.height.ceil()\n}", "    rect.size.height.ceil() * 0.0\n}", 1),
        source.replacen(
            "        Some(_) => std::process::exit(super::box_fit::DOES_NOT_FIT_EXIT),",
            "        Some(_) => std::process::exit(0),",
            1,
        ),
        // The parent stops reading a box that did not fit as a refusal, or
        // the dialog stops measuring its box (#1832).
        source.replacen(
            "        Ok(answer) if answer.box_did_not_fit => {\n            note_box_did_not_fit();\n            Err(PostDialogRefusal::TooLarge)\n        }\n",
            "",
            1,
        ),
        // The box that did not fit is refused but no longer noted for the
        // batch's next ask (#1832).
        source.replacen("            note_box_did_not_fit();\n", "", 1),
        source.replacen(
            "        Ok(answer) if answer.box_did_not_fit => Err(ReviewDialogRefusal::TooLarge),\n",
            "",
            1,
        ),
        source.replacen(
            "        Ok(answer) if answer.box_did_not_fit => Err(MastersDialogRefusal::TooLarge),\n",
            "",
            1,
        ),
        source.replacen("super::box_fit::guarded(|owner| {", "(|owner| {", 1),
        replace_last(&source, "super::box_fit::guarded(|owner| {", "(|owner| {"),
        // The post's box no longer owned by the hidden topmost window (#1780).
        source.replacen(
            POST_DIALOG_WINDOWS,
            &POST_DIALOG_WINDOWS.replacen("                owner,\n", "                std::ptr::null_mut(),\n", 1),
            1,
        ),
        source.replacen(
            "box_did_not_fit: status.code() == Some(super::box_fit::DOES_NOT_FIT_EXIT),",
            "box_did_not_fit: false,",
            1,
        ),
        source.replacen("\"Post voucher\"", "\"Cancel\"", 1),
        source.replacen("\"I reviewed it\"", "\"Cancel\"", 1),
        source.replacen(
            "confirm_with(&executable, count, &shown).await\n}",
            "let _ = (executable, count, shown);\n    Ok(())\n}",
            1,
        ),
        source.replacen(
            "confirm_review_with(&executable, kind, count, &shown).await\n}",
            "let _ = (executable, count, shown);\n    Ok(())\n}",
            1,
        ),
        source.replacen(
            "Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),",
            "Ok(answer) if answer.exited_cleanly => Ok(()),",
            1,
        ),
        source.replacen(
            "Ok(answer) if answer.token_matched => Ok(()),",
            "Ok(_) => Ok(()),",
            1,
        ),
        // A Windows-only twin that approves, beside the real one made
        // non-Windows: every pinned body is still present.
        source.replacen(
            CONFIRM_WITH,
            &format!(
                "#[cfg(not(windows))]\n{CONFIRM_WITH}\n#[cfg(windows)]\nasync fn confirm_with(_: &std::path::Path, _: VoucherCount, _: &str) -> Result<(), PostDialogRefusal> {{\n    Ok(())\n}}"
            ),
            1,
        ),
        format!(
            "{source}\n#[cfg(windows)]\nfn dialog_token(prefix: &str, _: &str) -> String {{\n    prefix.to_string()\n}}\n"
        ),
        format!("{source}\n#[cfg_attr(windows, allow(unused))]\nfn extra() {{}}\n"),
        source.replacen(
            CONFIRM_WITH,
            &CONFIRM_WITH.replacen(
                "        Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),",
                "        Ok(answer) if answer.exited_cleanly => Ok(()),\n        Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),",
                1,
            ),
            1,
        ),
        // The review dialog's clean-exit arm (#689) turned into an approval.
        source.replacen(
            "Ok(answer) if answer.exited_cleanly => Err(ReviewDialogRefusal::Unavailable),",
            "Ok(answer) if answer.exited_cleanly => Ok(()),",
            1,
        ),
        // A Windows-only review twin that acknowledges, beside the real one
        // made non-Windows.
        source.replacen(
            CONFIRM_REVIEW_WITH,
            &format!(
                "#[cfg(not(windows))]\n{CONFIRM_REVIEW_WITH}\n#[cfg(windows)]\nasync fn confirm_review_with(_: &std::path::Path, _: &str) -> Result<(), ReviewDialogRefusal> {{\n    Ok(())\n}}"
            ),
            1,
        ),
        source.replacen("\"Yes\";", "\"No\";", 1),
        // A held dialog's refusal stamped as another dialog's, or a task that
        // ended without an answer read as a person's decline (#1942).
        source.replacen(
            ".map_err(DialogRefusal::Post)",
            ".map_err(|_| DialogRefusal::ENDED_UNANSWERED)",
            1,
        ),
        source.replacen(
            ".map_err(DialogRefusal::Masters)",
            ".map_err(|_| DialogRefusal::ENDED_UNANSWERED)",
            1,
        ),
        source.replacen(
            "Self::Post(PostDialogRefusal::Unavailable);",
            "Self::Post(PostDialogRefusal::Declined);",
            1,
        ),
        source.replacen(
            "Ok(Err(_)) => Ok((Err(DialogRefusal::ENDED_UNANSWERED), Answered::now(false))),",
            "Ok(Err(_)) => Ok((Err(DialogRefusal::Post(PostDialogRefusal::Declined)), Answered::now(false))),",
            1,
        ),
        source.replacen(
            "None if finished => Some(DialogRefusal::ENDED_UNANSWERED),",
            "None if finished => Some(DialogRefusal::Post(PostDialogRefusal::Declined)),",
            1,
        ),
        // The ledger dialog approves on anything but its own button,
        // reads as the decline, or defaults to Yes (Windows MB_DEFBUTTON1).
        // Inside the ledger dialog itself: the review's dialog compares its
        // own `button` the same way and comes first in the file.
        source.replacen(
            MASTERS_DIALOG,
            &MASTERS_DIALOG.replacen(
                "== rfd::MessageDialogResult::Custom(button)",
                "!= rfd::MessageDialogResult::Custom(button)",
                1,
            ),
            1,
        ),
        source.replacen("\"Create ledger\"", "\"Cancel\"", 1),
        // A batch's box is asked about one ledger whatever the batch holds.
        source.replacen(
            "VoucherCount::new(batch.len())",
            "VoucherCount::new(1)",
            1,
        ),
        source.replacen(
            MASTERS_DIALOG_WINDOWS,
            &MASTERS_DIALOG_WINDOWS.replace("MB_DEFBUTTON2", "MB_DEFBUTTON1"),
            1,
        ),
        source.replacen(
            MASTERS_DIALOG_WINDOWS,
            &MASTERS_DIALOG_WINDOWS.replacen("answer == IDYES", "answer != IDNO", 1),
            1,
        ),
        // The ledger dialog's title reads as the post's, or its count guard
        // is gone, so a count over the batch limit would show it.
        source.replacen(
            "const MASTERS_TITLE: &str = \"ComplyEaze Bridge — create one ledger?\";",
            "const MASTERS_TITLE: &str = \"ComplyEaze Bridge — approve one voucher\";",
            1,
        ),
        source.replacen(
            MASTERS_DIALOG,
            &MASTERS_DIALOG.replacen("masters_words(count)", "masters_words(ONE_ITEM)", 1),
            1,
        ),
        source.replacen(
            MASTERS_DIALOG_WINDOWS,
            &MASTERS_DIALOG_WINDOWS.replacen("masters_words(count)", "masters_words(ONE_ITEM)", 1),
            1,
        ),
        source.replacen(
            "confirm_masters_with(&executable, preview.count, &shown).await\n}",
            "let _ = (executable, shown);\n    Ok(())\n}",
            1,
        ),
        // The one-ledger decision approves a clean exit with no token, or on
        // the token alone, or is asked in another dialog's mode or with
        // another's token or count.
        source.replacen(
            CONFIRM_MASTERS_WITH,
            &CONFIRM_MASTERS_WITH.replacen(
                "Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),",
                "Ok(answer) if answer.exited_cleanly => Ok(()),",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_MASTERS_WITH,
            &CONFIRM_MASTERS_WITH.replacen(
                "Ok(answer) if answer.exited_cleanly => Err(MastersDialogRefusal::Unavailable),",
                "Ok(answer) if answer.exited_cleanly => Ok(()),",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_MASTERS_WITH,
            &CONFIRM_MASTERS_WITH.replacen("\"--confirm-masters\"", "\"--confirm-journal\"", 1),
            1,
        ),
        source.replacen(
            CONFIRM_MASTERS_WITH,
            &CONFIRM_MASTERS_WITH.replacen("MASTERS_TOKEN_PREFIX", "POST_TOKEN_PREFIX", 1),
            1,
        ),
        source.replacen(
            CONFIRM_MASTERS_WITH,
            &CONFIRM_MASTERS_WITH.replacen("        count,\n", "        VoucherCount(NonZeroUsize::MAX),\n", 1),
            1,
        ),
        source.replacen(
            CONFIRM_MASTERS_WITH,
            &CONFIRM_MASTERS_WITH.replacen("MAX_PREVIEW_BYTES", "usize::MAX", 1),
            1,
        ),
        // A Windows-only twin that approves, beside the real one made
        // non-Windows.
        source.replacen(
            CONFIRM_MASTERS_WITH,
            &format!(
                "#[cfg(not(windows))]\n{CONFIRM_MASTERS_WITH}\n#[cfg(windows)]\nasync fn confirm_masters_with(_: &std::path::Path, _: &str) -> Result<(), MastersDialogRefusal> {{\n    Ok(())\n}}"
            ),
            1,
        ),
        // The stock-item dialog approves only on its own positive button, in
        // its own mode, with its own token, for one item and a fitting box.
        source.replacen(
            STOCK_ITEM_DIALOG,
            &STOCK_ITEM_DIALOG.replacen(
                "== rfd::MessageDialogResult::Custom(button)",
                "!= rfd::MessageDialogResult::Custom(button)",
                1,
            ),
            1,
        ),
        source.replacen("\"Create stock item\"", "\"Cancel\"", 1),
        source.replacen(
            STOCK_ITEM_DIALOG_WINDOWS,
            &STOCK_ITEM_DIALOG_WINDOWS.replace("MB_DEFBUTTON2", "MB_DEFBUTTON1"),
            1,
        ),
        source.replacen(
            STOCK_ITEM_DIALOG_WINDOWS,
            &STOCK_ITEM_DIALOG_WINDOWS.replacen("answer == IDYES", "answer != IDNO", 1),
            1,
        ),
        source.replacen(
            "const STOCK_ITEM_TITLE: &str = \"ComplyEaze Bridge — create one stock item?\";",
            "const STOCK_ITEM_TITLE: &str = \"ComplyEaze Bridge — approve one voucher\";",
            1,
        ),
        source.replacen(
            "const STOCK_ITEM_TOKEN_PREFIX: &str = \"bridge-create-stock-item:\";",
            "const STOCK_ITEM_TOKEN_PREFIX: &str = \"bridge-create-ledger:\";",
            1,
        ),
        source.replacen(
            STOCK_ITEM_DIALOG,
            &STOCK_ITEM_DIALOG.replacen(
                "stock_item_words(count)",
                "stock_item_words(ONE_STOCK_ITEM)",
                1,
            ),
            1,
        ),
        source.replacen(
            STOCK_ITEM_DIALOG_WINDOWS,
            &STOCK_ITEM_DIALOG_WINDOWS.replacen(
                "stock_item_words(count)",
                "stock_item_words(ONE_STOCK_ITEM)",
                1,
            ),
            1,
        ),
        source.replacen(
            STOCK_ITEM_WORDS,
            &STOCK_ITEM_WORDS.replacen(
                "Some(_) => None,",
                "Some(_) => Some((STOCK_ITEM_TITLE.into(), STOCK_ITEM_BUTTON.into())),",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_DIALOG,
            &CONFIRM_STOCK_ITEM_DIALOG.replacen(
                "confirm_stock_item_with(&executable, &shown).await\n}",
                "let _ = (executable, shown);\n    Ok(())\n}",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_DIALOG,
            &CONFIRM_STOCK_ITEM_DIALOG.replacen(
                "displayed_text(Shown::StockItem, ONE_STOCK_ITEM, preview)",
                "preview.to_string()",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &CONFIRM_STOCK_ITEM_WITH.replacen(
                "Ok(answer) if answer.token_matched && answer.exited_cleanly => Ok(()),",
                "Ok(answer) if answer.exited_cleanly => Ok(()),",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &CONFIRM_STOCK_ITEM_WITH.replacen(
                "Ok(answer) if answer.exited_cleanly => Err(StockItemDialogRefusal::Unavailable),",
                "Ok(answer) if answer.exited_cleanly => Ok(()),",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &CONFIRM_STOCK_ITEM_WITH.replacen(
                "\"--confirm-stock-item\"",
                "\"--confirm-masters\"",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &CONFIRM_STOCK_ITEM_WITH.replacen(
                "STOCK_ITEM_TOKEN_PREFIX",
                "MASTERS_TOKEN_PREFIX",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &CONFIRM_STOCK_ITEM_WITH.replacen(
                "        ONE_STOCK_ITEM,\n",
                "        VoucherCount(NonZeroUsize::MAX),\n",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &CONFIRM_STOCK_ITEM_WITH.replacen("MAX_PREVIEW_BYTES", "usize::MAX", 1),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &CONFIRM_STOCK_ITEM_WITH.replacen(
                "        Ok(answer) if answer.box_did_not_fit => Err(StockItemDialogRefusal::TooLarge),\n",
                "",
                1,
            ),
            1,
        ),
        source.replacen(
            CONFIRM_STOCK_ITEM_WITH,
            &format!(
                "#[cfg(not(windows))]\n{CONFIRM_STOCK_ITEM_WITH}\n#[cfg(windows)]\nasync fn confirm_stock_item_with(_: &std::path::Path, _: &str) -> Result<(), StockItemDialogRefusal> {{\n    Ok(())\n}}"
            ),
            1,
        ),
        source.replacen(STOCK_ITEM_DIALOG, &discard_answer(STOCK_ITEM_DIALOG), 1),
        source.replacen(
            STOCK_ITEM_DIALOG_WINDOWS,
            &discard_answer(STOCK_ITEM_DIALOG_WINDOWS),
            1,
        ),
        source.replacen(
            STOCK_ITEM_DIALOG,
            &STOCK_ITEM_DIALOG.replacen("    exit_unless_the_alert_fits(preview);\n", "", 1),
            1,
        ),
        source.replacen(
            STOCK_ITEM_DIALOG_WINDOWS,
            &STOCK_ITEM_DIALOG_WINDOWS.replacen(
                "super::box_fit::guarded(|owner| {",
                "(|owner| {",
                1,
            ),
            1,
        ),
        // The two replace_last rows above now reach the stock boxes. Keep an
        // explicit mutation for each ledger box as well.
        source.replacen(
            MASTERS_DIALOG,
            &MASTERS_DIALOG.replacen("    exit_unless_the_alert_fits(preview);\n", "", 1),
            1,
        ),
        source.replacen(
            MASTERS_DIALOG_WINDOWS,
            &MASTERS_DIALOG_WINDOWS.replacen(
                "super::box_fit::guarded(|owner| {",
                "(|owner| {",
                1,
            ),
            1,
        ),
        // The post and review dialogs asked in the one-ledger mode.
        source.replacen(
            CONFIRM_WITH,
            &CONFIRM_WITH.replacen("\"--confirm-journal\"", "\"--confirm-masters\"", 1),
            1,
        ),
        // The review's mode now comes from the kind's table, not from the
        // function, so the review is sent to the one-ledger mode there.
        source.replacen(
            "Self::Review => (\"--confirm-review\", REVIEW_TOKEN_PREFIX),",
            "Self::Review => (\"--confirm-masters\", REVIEW_TOKEN_PREFIX),",
            1,
        ),
        // The one-ledger dialogs discard their answer: they still compute the
        // comparison, then return true.
        source.replacen(MASTERS_DIALOG, &discard_answer(MASTERS_DIALOG), 1),
        source.replacen(
            MASTERS_DIALOG_WINDOWS,
            &discard_answer(MASTERS_DIALOG_WINDOWS),
            1,
        ),
        // A batch's post button reads as the decline, or the dialog shows one
        // button and compares against another (#746).
        source.replacen("format!(\"Post {count} vouchers\")", "\"Cancel\".into()", 1),
        source.replacen("            button.clone(),\n", "            \"Post\".into(),\n", 1),
        // The Windows post dialog asks the review's question, so Yes reads as
        // recording a review while it posts (#746).
        source.replacen(
            "None => \"ComplyEaze Bridge — post this voucher?\".into(),",
            "None => \"ComplyEaze Bridge — record that you reviewed this voucher?\".into(),",
            1,
        ),
        source.replacen(
            "format!(\"ComplyEaze Bridge — post {count} vouchers?\")",
            "format!(\"ComplyEaze Bridge — record that you reviewed these {count} vouchers?\")",
            1,
        ),
        // A review dialog's title reads as approving a post (#746).
        source.replacen(
            "format!(\"ComplyEaze Bridge — record that you reviewed {count} vouchers\")",
            "format!(\"ComplyEaze Bridge — approve {count} vouchers\")",
            1,
        ),
        // The Windows review dialog asks the post's question (#746).
        source.replacen(
            "format!(\"ComplyEaze Bridge — record that you reviewed these {count} vouchers?\")",
            "format!(\"ComplyEaze Bridge — post {count} vouchers?\")",
            1,
        ),
        // rfd post dialog discards its answer: it still computes the comparison, then returns true.
        source.replacen(POST_DIALOG, &discard_answer(POST_DIALOG), 1),
        // Windows post dialog discards its answer: it still computes the comparison, then returns true.
        source.replacen(POST_DIALOG_WINDOWS, &discard_answer(POST_DIALOG_WINDOWS), 1),
        // rfd review dialog discards its answer: it still computes the comparison, then returns true.
        source.replacen(REVIEW_ACK_DIALOG, &discard_answer(REVIEW_ACK_DIALOG), 1),
        // Windows review dialog discards its answer: it still computes the comparison, then returns true.
        source.replacen(
            REVIEW_ACK_DIALOG_WINDOWS,
            &discard_answer(REVIEW_ACK_DIALOG_WINDOWS),
            1,
        ),
        // The release dialogs discard their answer (#1828).
        source.replacen(RELEASE_ACK_DIALOG, &discard_answer(RELEASE_ACK_DIALOG), 1),
        source.replacen(
            RELEASE_ACK_DIALOG_WINDOWS,
            &discard_answer(RELEASE_ACK_DIALOG_WINDOWS),
            1,
        ),
        // The settle dialogs discard their answer, read as the decline, are
        // titled a review, or are shown in the review's mode (#1709).
        source.replacen(SETTLE_ACK_DIALOG, &discard_answer(SETTLE_ACK_DIALOG), 1),
        source.replacen(
            SETTLE_ACK_DIALOG_WINDOWS,
            &discard_answer(SETTLE_ACK_DIALOG_WINDOWS),
            1,
        ),
        source.replacen("\"Close the batch\"", "\"Cancel\"", 1),
        source.replacen(
            "\"ComplyEaze Bridge — close this batch\".into()",
            "\"ComplyEaze Bridge — record that you reviewed one voucher\".into()",
            1,
        ),
        source.replacen(
            "Self::Settle => (\"--confirm-settle\", SETTLE_TOKEN_PREFIX),",
            "Self::Settle => (\"--confirm-review\", REVIEW_TOKEN_PREFIX),",
            1,
        ),
        source.replacen(
            SETTLE_ACK_DIALOG_WINDOWS,
            &SETTLE_ACK_DIALOG_WINDOWS.replace("MB_DEFBUTTON2", "MB_DEFBUTTON1"),
            1,
        ),
        // The row release dialogs discard their answer, read as the decline,
        // are titled a review, or are shown in another dialog's mode (#1038).
        source.replacen(RELEASE_ROWS_ACK_DIALOG, &discard_answer(RELEASE_ROWS_ACK_DIALOG), 1),
        source.replacen(
            RELEASE_ROWS_ACK_DIALOG_WINDOWS,
            &discard_answer(RELEASE_ROWS_ACK_DIALOG_WINDOWS),
            1,
        ),
        source.replacen("\"Release the rows\"", "\"Cancel\"", 1),
        source.replacen(
            "\"ComplyEaze Bridge — release this batch's rows\".into()",
            "\"ComplyEaze Bridge — record that you reviewed one voucher\".into()",
            1,
        ),
        source.replacen(
            "Self::RowRelease => (\"--confirm-row-release\", RELEASE_ROWS_TOKEN_PREFIX),",
            "Self::RowRelease => (\"--confirm-release\", RELEASE_TOKEN_PREFIX),",
            1,
        ),
        source.replacen(
            RELEASE_ROWS_ACK_DIALOG_WINDOWS,
            &RELEASE_ROWS_ACK_DIALOG_WINDOWS.replace("MB_DEFBUTTON2", "MB_DEFBUTTON1"),
            1,
        ),
        // A release reads as the decline, is titled a review, or is shown in the
        // review's mode or answered with its token (#1828).
        source.replacen("\"Release the stop\"", "\"Cancel\"", 1),
        source.replacen(
            "\"ComplyEaze Bridge — release the invoice stop\".into()",
            "\"ComplyEaze Bridge — record that you reviewed one voucher\".into()",
            1,
        ),
        source.replacen(
            "Self::StopRelease => (\"--confirm-release\", RELEASE_TOKEN_PREFIX),",
            "Self::StopRelease => (\"--confirm-review\", REVIEW_TOKEN_PREFIX),",
            1,
        ),
        // Two modes share a token, the Windows release box asks the review's
        // question, or loses its default No (#1828).
        source.replacen(
            "\"bridge-review-acknowledged:\"",
            "\"bridge-stop-release-acknowledged:\"",
            1,
        ),
        source.replacen(
            "\"ComplyEaze Bridge — release the invoice stop for this company?\".into()",
            "\"ComplyEaze Bridge — record that you reviewed this voucher?\".into()",
            1,
        ),
        source.replacen(
            RELEASE_ACK_DIALOG_WINDOWS,
            &RELEASE_ACK_DIALOG_WINDOWS.replace("MB_DEFBUTTON2", "MB_DEFBUTTON1"),
            1,
        ),
    ] {
        assert_ne!(broken, source);
        assert!(!dialog_answer_problems(&broken).is_empty());
    }
}

const CONFIRM_STOCK_ITEM: &str = r#"    pub(crate) async fn confirm_stock_item(
        prepared: PreparedStockItem,
        preview: String,
        company_marks_request: AgentReadRequest,
        parse_marks: CompanyMarksParser,
        batch_id: String,
    ) -> Result<Self, StockItemDialogRefusal> {
        let admission = MasterAdmission::stock_item(prepared, parse_marks, batch_id);
        approve_stock_item(&preview).await?;
        Ok(Self {
            kind: ApprovedKind::Masters(Box::new(admission)),
            company_marks_request,
        })
    }"#;

/// The stock-item admission's one maker. Only `confirm_stock_item` calls it, and
/// holds what it makes only after the dialog approves. It renders the bytes
/// once and binds the batch at birth.
const STOCK_ITEM_ADMISSION: &str = r#"    fn stock_item(
        prepared: PreparedStockItem,
        parse_marks: CompanyMarksParser,
        batch_id: String,
    ) -> Self {
        let rendered = render_stock_item_create(&prepared);
        Self {
            writes: MasterWrites::StockItem(StockItemAdmission {
                prepared,
                rendered,
                parse_marks,
                batch_id,
            }),
        }
    }"#;

/// `PreparedStockItem` with its fields private to its module. It is `Clone`:
/// one approval is redeemed once because `take_for_dispatch` removes the held
/// approval by value, `RecordedIntent` is neither `Clone` nor `Default` and the
/// send takes it by value, and the journal admits one intent per batch; until
/// the stock send exists, only the stock recheck, which nothing shipped calls,
/// admits a queued stock item.
const PREPARED_STRUCT: &str = r#"    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct PreparedStockItem {
        company: VerifiedCompanyIdentity,
        writes: StockItemWrites,
    }"#;

/// The lines of `source` that begin an `impl` naming `name`: one inherent block
/// each, and no trait impl (`Default`, `From`) that could make another.
fn impl_lines_naming(source: &str, name: &str) -> usize {
    source
        .lines()
        .filter(|line| line.trim_start().starts_with("impl") && line.contains(name))
        .count()
}

const PREPARED_MAKERS: &str = r#"    impl PreparedStockItem {
        /// Takes the draft's writes and its catalogue's company, refusing what
        /// `create_text_refusal` refuses.
        pub(crate) fn from_draft(draft: StockItemDraft<'_>) -> Result<Self, CreateRenderRefusal> {
            create_text_refusal(&draft.writes)?;
            let company = draft.sibling.sibling().catalogue().company().clone();
            Ok(Self {
                company,
                writes: draft.writes,
            })
        }

        pub(crate) fn company(&self) -> &VerifiedCompanyIdentity {
            &self.company
        }

        pub(crate) fn writes(&self) -> &StockItemWrites {
            &self.writes
        }
    }"#;

/// The one ask of the stock-item dialog: `confirm_stock_item` on the dialog's
/// own task, its refusal stamped as the stock-item dialog's.
const ASK_STOCK_ITEM: &str = r#"    pub(crate) fn ask_stock_item(
        prepared: PreparedStockItem,
        preview: String,
        company_marks_request: AgentReadRequest,
        parse_marks: CompanyMarksParser,
        batch_id: String,
    ) -> Self {
        Self::stamped(
            async move {
                ApprovedImport::confirm_stock_item(
                    prepared,
                    preview,
                    company_marks_request,
                    parse_marks,
                    batch_id,
                )
                .await
                .map_err(DialogRefusal::StockItem)
            },
            None,
        )
    }"#;

/// The coordinator: the one place a draft becomes a Create, beside the preview
/// built from the same draft.
const SHOW_STOCK_ITEM_DRAFT: &str = r#"#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn show_stock_item_draft(
    draft: StockItemDraft<'_>,
    origin: &str,
) -> Result<ShownStockItem, StockItemReviewError> {
    let preview = stock_item_review_text(&draft, origin)?;
    let prepared =
        PreparedStockItem::from_draft(draft).map_err(StockItemReviewError::NotRenderable)?;
    Ok(ShownStockItem {
        prepared,
        preview,
        origin: origin.to_string(),
    })
}"#;

/// The one caller of `ask_stock_item`, with the stock marks parser; it builds
/// the binding and the held request from the same item.
const SHOWN_ASK: &str = r#"    pub(super) fn ask(
        self,
        company_marks_request: AgentReadRequest,
        batch_id: String,
    ) -> AskedStockItem {
        let binding = ApprovalBinding::stock_item(&self.origin, &self.prepared, &self.preview);
        let held = HeldRequest::StockItem(HeldStockItem {
            prepared: Box::new(self.prepared.clone()),
        });
        let dialog = PendingPostApproval::ask_stock_item(
            self.prepared,
            self.preview,
            company_marks_request,
            super::master_post::stock_company_marks,
            batch_id,
        );
        AskedStockItem {
            binding,
            dialog,
            held,
        }
    }"#;

/// The fresh binding of what was shown, for the take.
const SHOWN_BINDING: &str = r#"    pub(super) fn binding(&self) -> ApprovalBinding {
        ApprovalBinding::stock_item(&self.origin, &self.prepared, &self.preview)
    }"#;

/// The shown item's three readers for the stock prepare: the preview, the same
/// preview masked through the one layout, and the journal batch, built from the
/// shown item's own company and writes. None hands out the prepared item.
const SHOWN_PREVIEW: &str = r#"    pub(super) fn preview(&self) -> &str {
        &self.preview
    }"#;

const SHOWN_MASKED: &str = r#"    pub(super) fn masked_preview(&self) -> String {
        let (company, writes) = (self.prepared.company(), self.prepared.writes());
        stock_item_lines(company, writes, &self.origin, |text| {
            if bridge_tally_protocol::is_tally_reserved_root(text) {
                text.to_string()
            } else {
                super::super::mask(text)
            }
        })
        .join("\n")
    }"#;

const SHOWN_BATCH: &str = r#"    pub(super) fn batch(&self, batch_id: String) -> Result<StockItemBatch, CreateRenderRefusal> {
        StockItemBatch::new(batch_id, self.prepared.company(), self.prepared.writes())
    }"#;

/// [`other_sources`] and the approvals holder, which that scan skips.
fn sources_with_approvals() -> Vec<(String, String)> {
    let mut sources = other_sources();
    sources.push((
        "src-tauri/src/agent_import_approval.rs".into(),
        read("src-tauri/src/agent_import_approval.rs"),
    ));
    sources
}

fn stock_approval_problems(
    approvals: &str,
    approvals_tests: &str,
    stock: &str,
    stock_tests: &str,
    review: &str,
    others: &[(String, String)],
) -> Vec<String> {
    let mut problems = Vec::new();
    for (text, pin, expected, label) in [
        (approvals, CONFIRM_STOCK_ITEM, 1, "confirm_stock_item"),
        (
            approvals,
            STOCK_ITEM_ADMISSION,
            1,
            "the stock-item admission",
        ),
        (
            approvals,
            "writes: MasterWrites::StockItem(StockItemAdmission {",
            1,
            "its one construction",
        ),
        (
            approvals,
            "MasterAdmission::stock_item(",
            1,
            "its one approved maker",
        ),
        (
            approvals_tests,
            "MasterWrites::StockItem(",
            0,
            "test construction",
        ),
        (
            approvals_tests,
            "MasterAdmission::stock_item(",
            0,
            "test admission use",
        ),
        (stock, PREPARED_MAKERS, 1, "PreparedStockItem makers"),
        (
            stock,
            PREPARED_STRUCT,
            1,
            "PreparedStockItem and its private fields",
        ),
        (stock, "mod prepared {", 1, "its private module"),
        (approvals, ASK_STOCK_ITEM, 1, "ask_stock_item"),
        (review, SHOW_STOCK_ITEM_DRAFT, 1, "the coordinator"),
        (review, SHOWN_ASK, 1, "its one ask"),
    ] {
        if text.matches(pin).count() != expected {
            problems.push(format!("expected {expected} of {label}"));
        }
    }
    // A brace after the name, other than after `->`, is its declaration, its
    // impl or a struct literal.
    let braces = |text: &str| {
        text.matches("PreparedStockItem {").count() - text.matches("-> PreparedStockItem {").count()
    };
    if braces(stock) != 2 || braces(stock_tests) != 0 {
        problems.push("PreparedStockItem must be built only inside its module".into());
    }
    if impl_lines_naming(stock, "PreparedStockItem") != 1 {
        problems.push("expected one impl naming PreparedStockItem".into());
    }
    if impl_lines_naming(stock_tests, "PreparedStockItem") != 0 {
        problems.push("expected no test impl naming PreparedStockItem".into());
    }
    let impls_elsewhere = others
        .iter()
        .filter(|(path, _)| !path.ends_with("stock_item_create.rs"))
        .map(|(_, text)| impl_lines_naming(text, "PreparedStockItem"))
        .sum::<usize>();
    if impls_elsewhere != 0 {
        problems.push("PreparedStockItem must be implemented only in its module".into());
    }
    let prepared_elsewhere = others
        .iter()
        .filter(|(path, _)| !path.ends_with("agent_master_review.rs"))
        .map(|(_, text)| text.matches("PreparedStockItem::from_draft(").count())
        .sum::<usize>();
    let prepared_in_review = others
        .iter()
        .filter(|(path, _)| path.ends_with("agent_master_review.rs"))
        .map(|(_, text)| text.matches("PreparedStockItem::from_draft(").count())
        .sum::<usize>();
    if prepared_elsewhere != 0 || prepared_in_review != 1 {
        problems
            .push("PreparedStockItem::from_draft must be called only by its coordinator".into());
    }
    let stock_calls = others
        .iter()
        .map(|(_, text)| text.matches("::confirm_stock_item(").count())
        .sum::<usize>();
    let ask_calls = others
        .iter()
        .filter(|(path, _)| is_source(path, "src/tally/approved_import.rs"))
        .map(|(_, text)| text.matches("::confirm_stock_item(").count())
        .sum::<usize>();
    if stock_calls != 1 || ask_calls != 1 {
        problems.push("confirm_stock_item must be called only by ask_stock_item".into());
    }
    // Named once where it is defined and once where `ShownStockItem::ask`
    // calls it, and nowhere else: no second caller and no alias.
    for (path, text) in others {
        let allowed = usize::from(
            is_source(path, "src/tally/approved_import.rs")
                || is_source(path, "src/agent_master_review.rs"),
        );
        if text.matches("ask_stock_item").count() != allowed {
            problems.push(format!("{path} names ask_stock_item outside its one call"));
        }
    }
    problems
}

/// `ShownStockItem`, `AskedStockItem` and `HeldStockItem`: private fields,
/// their one attribute and no derive, one inherent impl each, and one literal
/// each, in `show_stock_item_draft` and in `ShownStockItem::ask` (twice); their
/// tests build none. A held stock request is so made only by `ask`.
const SHOWN_STRUCT: &str = r#"pub(super) struct ShownStockItem {
    prepared: PreparedStockItem,
    preview: String,
    origin: String,
}"#;

const ASKED_STRUCT: &str = r#"pub(super) struct AskedStockItem {
    binding: ApprovalBinding,
    dialog: PendingPostApproval,
    held: HeldRequest,
}"#;

const HELD_STRUCT: &str = r#"pub(super) struct HeldStockItem {
    prepared: Box<PreparedStockItem>,
}"#;

/// `literals_of` counts `HeldStockItem {`; it sees neither `Self {` nor a
/// renamed type. So the held item's one impl is pinned whole, the coordinator
/// writes no `Self {` at all, and no source renames the type.
const HELD_IMPL: &str = r#"impl HeldStockItem {
    /// The item held, for the comparison with the approved bytes.
    pub(super) fn prepared(&self) -> &PreparedStockItem {
        &self.prepared
    }
}"#;

fn held_stock_item_aliases(others: &[(String, String)]) -> bool {
    others.iter().any(|(_, text)| {
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        flat.contains("= HeldStockItem") || flat.contains("HeldStockItem as ")
    })
}

fn shown_stock_item_problems(
    review: &str,
    review_tests: &str,
    others: &[(String, String)],
) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, pin, maker) in [
        (
            "ShownStockItem",
            SHOWN_STRUCT,
            "pub(super) fn show_stock_item_draft(",
        ),
        ("AskedStockItem", ASKED_STRUCT, "    pub(super) fn ask("),
        ("HeldStockItem", HELD_STRUCT, "    pub(super) fn ask("),
    ] {
        if review.matches(pin).count() != 1
            || attributes_above(review, pin) != ["#[cfg_attr(not(test), allow(dead_code))]"]
        {
            problems.push(format!(
                "{name}'s fields are private and it derives nothing"
            ));
        }
        let impls: usize = (others.iter())
            .map(|(_, text)| impl_lines_naming(text, name))
            .sum();
        if impls != 1 || impl_lines_naming(review_tests, name) != 0 {
            problems.push(format!("{name} has one inherent impl and no trait impl"));
        }
        let literals: usize = (others.iter())
            .map(|(_, text)| literals_of(text, name))
            .sum();
        let maker = fn_body(review, maker);
        if literals != 1 || literals_of(maker, name) != 1 || literals_of(review_tests, name) != 0 {
            problems.push(format!("{name} is built only by its one maker"));
        }
    }
    if review.matches(HELD_IMPL).count() != 1
        || review.contains("Self {")
        || review.contains("Self{")
        || held_stock_item_aliases(others)
    {
        problems.push("HeldStockItem's impl only reads it, and nothing renames it".into());
    }
    problems
}

/// A stock binding is built only in `ShownStockItem`'s impl, in `ask` and in
/// `binding`: nowhere else, the approvals holder included, builds one. The
/// held request `ask` builds is pinned with it; `HeldStockItem` keeps any
/// other code from building one.
fn stock_ask_parts_problems(others: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    let text_of = |source: &str| {
        let found = others.iter().find(|(path, _)| is_source(path, source));
        found.map_or(String::new(), |(_, text)| text.clone())
    };
    let (review, holder) = (
        text_of("src/agent_master_review.rs"),
        text_of("src/agent_import_approval.rs"),
    );
    let count = |needle: &str| -> usize {
        others
            .iter()
            .map(|(_, text)| text.matches(needle).count())
            .sum()
    };
    let shown = fn_body(&review, "impl ShownStockItem {");
    if review.matches(SHOWN_ASK).count() != 1 || review.matches(SHOWN_BINDING).count() != 1 {
        problems.push("ask and binding build from the shown item itself".into());
    }
    // Its only other readers are the preview, the masked preview and the
    // batch (five methods with `ask` and `binding`), and the batch is the one
    // stock journal batch made outside the journal's own file.
    if review.matches(SHOWN_PREVIEW).count() != 1
        || review.matches(SHOWN_MASKED).count() != 1
        || review.matches(SHOWN_BATCH).count() != 1
        || shown.matches("fn ").count() != 5
        || count("StockItemBatch::new(") != 1
    {
        problems.push("the prepare reads the shown item only by its preview and batch".into());
    }
    // The stock subject is built once, in the binding's maker; the holder's
    // other namings of it are the `{ .. }` patterns of its matches.
    let maker = holder
        .find("    pub(super) fn stock_item(")
        .map_or("", |at| {
            let rest = &holder[at..];
            &rest[..rest.find("\n    }\n").unwrap_or(rest.len())]
        });
    let subject = "BindingSubject::StockItem {";
    let subjects = holder.matches(subject).count() - holder.matches("StockItem { .. }").count();
    // `Self::stock_item` and `ApprovalBinding::stock_item`, called or aliased;
    // the module path `stock_item_create` aside.
    let named = holder.matches("::stock_item").count() - holder.matches("::stock_item_").count();
    if count("ApprovalBinding::stock_item") != 2
        || shown.matches("ApprovalBinding::stock_item(").count() != 2
        || holder.matches("stock_item(").count() != 1
        || named != 0
        || subjects != 1
        || maker.matches(subject).count() != 1
    {
        problems.push("a stock binding is built only by ShownStockItem".into());
    }
    problems
}

#[test]
fn one_ask_builds_the_stock_binding_and_held_request_and_nothing_else_does() {
    let sources = sources_with_approvals();
    assert_eq!(stock_ask_parts_problems(&sources), Vec::<String>::new());
    let edit = |source: &str, from: &str, to: &str| {
        let mut mutated = sources.clone();
        let entry = (mutated.iter_mut())
            .find(|(path, _)| is_source(path, source))
            .expect("the source is scanned");
        assert_eq!(entry.1.matches(from).count(), 1, "the edit starts once");
        entry.1 = entry.1.replacen(from, to, 1);
        mutated
    };
    let elsewhere = |text: &str| {
        let mut mutated = sources.clone();
        mutated.push(("src/elsewhere.rs".into(), text.into()));
        mutated
    };
    let review = "src/agent_master_review.rs";
    let holder = "src/agent_import_approval.rs";
    let tail = "\nfn approved(\n";
    let mutations = [
        // A binding built elsewhere, or in the approvals holder.
        elsewhere("let b = ApprovalBinding::stock_item(origin, &prepared, preview);"),
        edit(
            holder,
            tail,
            "\nfn other(p: &PreparedStockItem) -> ApprovalBinding { ApprovalBinding::stock_item(\"o\", p, \"x\") }\nfn approved(\n",
        ),
        edit(
            holder,
            "    pub(super) fn kind(&self) -> PostKind {\n        match self.subject {",
            "    fn other(p: &PreparedStockItem) -> Self {\n        Self::stock_item(\"o\", p, \"x\")\n    }\n\n    pub(super) fn kind(&self) -> PostKind {\n        match self.subject {",
        ),
        // The maker aliased, here or in the holder, and a second stock
        // subject built in the holder without the maker.
        elsewhere("let make = ApprovalBinding::stock_item;"),
        edit(
            holder,
            tail,
            "\nfn other() { let make = ApprovalBinding::stock_item; }\nfn approved(\n",
        ),
        edit(
            holder,
            "    pub(super) fn kind(&self) -> PostKind {\n        match self.subject {",
            "    fn other(p: &PreparedStockItem) -> Self {\n        let make = Self::stock_item;\n        make(\"o\", p, \"x\")\n    }\n\n    pub(super) fn kind(&self) -> PostKind {\n        match self.subject {",
        ),
        edit(
            holder,
            tail,
            "\nfn other(company: MasterCompanyTuple, writes: Box<StockItemWrites>) -> BindingSubject {\n    BindingSubject::StockItem { company, writes }\n}\nfn approved(\n",
        ),
        // A binding in `ask` built from another prepared value, and the fresh
        // binding built with another preview.
        edit(
            review,
            "        let binding = ApprovalBinding::stock_item(&self.origin, &self.prepared, &self.preview);\n",
            "        let binding = ApprovalBinding::stock_item(&self.origin, &other, &self.preview);\n",
        ),
        edit(
            review,
            "        ApprovalBinding::stock_item(&self.origin, &self.prepared, &self.preview)\n    }",
            "        ApprovalBinding::stock_item(&self.origin, &self.prepared, \"\")\n    }",
        ),
        // The held request in `ask` built from another value.
        edit(
            review,
            "            prepared: Box::new(self.prepared.clone()),\n",
            "            prepared: Box::new(other.clone()),\n",
        ),
        // The prepare's batch built from other writes, or elsewhere, and a
        // reader that hands out the prepared item.
        edit(
            review,
            "        StockItemBatch::new(batch_id, self.prepared.company(), self.prepared.writes())\n",
            "        StockItemBatch::new(batch_id, self.prepared.company(), &other)\n",
        ),
        elsewhere("let batch = StockItemBatch::new(id, &identity, &writes);"),
        edit(
            review,
            "                super::super::mask(text)\n",
            "                text.to_string()\n",
        ),
        edit(
            review,
            "    pub(super) fn preview(&self) -> &str {\n",
            "    pub(super) fn prepared(&self) -> &PreparedStockItem {\n        &self.prepared\n    }\n\n    pub(super) fn preview(&self) -> &str {\n",
        ),
    ];
    for (at, mutated) in mutations.iter().enumerate() {
        assert_ne!(mutated, &sources, "mutation {at} changed nothing");
        assert!(
            !stock_ask_parts_problems(mutated).is_empty(),
            "mutation {at}"
        );
    }
}

#[test]
fn shown_asked_and_held_stock_items_have_private_fields_no_derive_one_impl_and_one_literal() {
    let review = read("src-tauri/src/agent_master_review.rs");
    let review_tests = read("src-tauri/src/agent_master_review_tests.rs");
    let others = sources_with_approvals();
    assert_eq!(
        shown_stock_item_problems(&review, &review_tests, &others),
        Vec::<String>::new()
    );
    let in_review = |from: &str, to: &str| {
        assert_eq!(review.matches(from).count(), 1, "the edit starts once");
        let mut mutated = others.clone();
        let entry = (mutated.iter_mut())
            .find(|(path, _)| is_source(path, "src/agent_master_review.rs"))
            .expect("the coordinator is scanned");
        entry.1 = entry.1.replacen(from, to, 1);
        (entry.1.clone(), mutated)
    };
    let mut mutations = vec![
        in_review("    prepared: PreparedStockItem,\n", "    pub(super) prepared: PreparedStockItem,\n"),
        in_review(
            "#[cfg_attr(not(test), allow(dead_code))]\npub(super) struct ShownStockItem {",
            "#[cfg_attr(not(test), allow(dead_code))]\n#[derive(Clone)]\npub(super) struct ShownStockItem {",
        ),
        in_review(
            "#[cfg_attr(not(test), allow(dead_code))]\npub(super) struct ShownStockItem {",
            "#[derive(Default)]\n#[cfg_attr(not(test), allow(dead_code))]\npub(super) struct ShownStockItem {",
        ),
        in_review(
            "\n#[cfg(test)]\n#[path",
            "\nimpl Clone for ShownStockItem { fn clone(&self) -> Self { todo!() } }\n#[cfg(test)]\n#[path",
        ),
        in_review(
            "\n#[cfg(test)]\n#[path",
            "\nfn again(prepared: PreparedStockItem) -> ShownStockItem {\n    ShownStockItem { prepared, preview: String::new() }\n}\n#[cfg(test)]\n#[path",
        ),
        in_review("    held: HeldRequest,\n}", "    pub(super) held: HeldRequest,\n}"),
        in_review(
            "#[cfg_attr(not(test), allow(dead_code))]\npub(super) struct AskedStockItem {",
            "#[cfg_attr(not(test), allow(dead_code))]\n#[derive(Default)]\npub(super) struct AskedStockItem {",
        ),
        in_review(
            "\n#[cfg(test)]\n#[path",
            "\nfn again(binding: ApprovalBinding, dialog: PendingPostApproval, held: HeldRequest) -> AskedStockItem {\n    AskedStockItem { binding, dialog, held }\n}\n#[cfg(test)]\n#[path",
        ),
        in_review(
            "    prepared: Box<PreparedStockItem>,\n",
            "    pub(super) prepared: Box<PreparedStockItem>,\n",
        ),
        in_review(
            "#[cfg_attr(not(test), allow(dead_code))]\npub(super) struct HeldStockItem {",
            "#[cfg_attr(not(test), allow(dead_code))]\n#[derive(Clone)]\npub(super) struct HeldStockItem {",
        ),
        in_review(
            "\n#[cfg(test)]\n#[path",
            "\nfn again(prepared: Box<PreparedStockItem>) -> HeldRequest {\n    HeldRequest::StockItem(HeldStockItem { prepared })\n}\n#[cfg(test)]\n#[path",
        ),
        // A second maker inside the one impl, written as `Self {`.
        in_review(
            "        &self.prepared\n    }\n}",
            "        &self.prepared\n    }\n\n    pub(super) fn make(prepared: Box<PreparedStockItem>) -> Self {\n        Self { prepared }\n    }\n}",
        ),
        // The same, written as `Self{`.
        in_review(
            "        &self.prepared\n    }\n}",
            "        &self.prepared\n    }\n\n    pub(super) fn make(prepared: Box<PreparedStockItem>) -> Self {\n        Self{ prepared }\n    }\n}",
        ),
        // A renamed type, built under its other name.
        in_review(
            "\n#[cfg(test)]\n#[path",
            "\ntype Held = HeldStockItem;\nfn again(prepared: Box<PreparedStockItem>) -> Held {\n    Held { prepared }\n}\n#[cfg(test)]\n#[path",
        ),
    ];
    let mut renamed = others.clone();
    renamed.push((
        "src/elsewhere.rs".into(),
        "use super::master_review::{\n    HeldStockItem\n    as Held,\n};".into(),
    ));
    mutations.push((review.clone(), renamed));
    let mut elsewhere = others.clone();
    elsewhere.push((
        "src/elsewhere.rs".into(),
        "impl From<PreparedStockItem> for ShownStockItem {}".into(),
    ));
    mutations.push((review.clone(), elsewhere));
    for (at, (mutated_review, mutated)) in mutations.iter().enumerate() {
        assert_ne!(mutated, &others, "mutation {at} changed nothing");
        assert!(
            !shown_stock_item_problems(mutated_review, &review_tests, mutated).is_empty(),
            "mutation {at}"
        );
    }
    let test_literal = format!(
        "{review_tests}\nfn f(prepared: PreparedStockItem) {{ let _ = ShownStockItem {{ prepared, preview: String::new() }}; }}"
    );
    assert!(!shown_stock_item_problems(&review, &test_literal, &others).is_empty());
}

#[test]
fn a_stock_item_approval_is_made_only_after_the_stock_item_dialog_approves() {
    let approvals = read("src-tauri/src/tally/approved_import.rs");
    let approvals_tests = read("src-tauri/src/tally/approved_import_tests.rs");
    let stock = read("src-tauri/src/tally/stock_item_create.rs");
    let stock_tests = read("src-tauri/src/tally/stock_item_create_tests.rs");
    let review = read("src-tauri/src/agent_master_review.rs");
    let others = sources_with_approvals();
    // This scan skips files named *_tests.rs, *_tests_* or tests.rs, rather
    // than literally every non-test source; the approvals holder is read.
    assert_eq!(
        stock_approval_problems(
            &approvals,
            &approvals_tests,
            &stock,
            &stock_tests,
            &review,
            &others,
        ),
        Vec::<String>::new()
    );

    let without_approval = approvals.replace(
        CONFIRM_STOCK_ITEM,
        &CONFIRM_STOCK_ITEM.replace("        approve_stock_item(&preview).await?;\n", ""),
    );
    assert_ne!(without_approval, approvals);
    assert!(!stock_approval_problems(
        &without_approval,
        &approvals_tests,
        &stock,
        &stock_tests,
        &review,
        &others,
    )
    .is_empty());

    // The old Clone mutations on `ShownDraft` and `StockItemConfirmation` are
    // gone with no replacement: single use rests where `PREPARED_STRUCT` says.
    for stock_text in [
        stock.replace(
            PREPARED_STRUCT,
            &PREPARED_STRUCT.replace("        company:", "        pub(crate) company:"),
        ),
        stock.replace(
            PREPARED_STRUCT,
            &PREPARED_STRUCT.replace("Debug, Clone,", "Debug, Clone, Default,"),
        ),
        format!("{stock}\nimpl From<StockItemWrites> for PreparedStockItem {{ fn from(_: StockItemWrites) -> Self {{ todo!() }} }}"),
        format!("{stock}\nimpl PreparedStockItem {{ fn again(writes: StockItemWrites) -> Self {{ todo!() }} }}"),
    ] {
        assert_ne!(stock_text, stock, "the mutation changed nothing");
        assert!(!stock_approval_problems(
            &approvals,
            &approvals_tests,
            &stock_text,
            &stock_tests,
            &review,
            &others,
        )
        .is_empty());
    }

    let second_maker = format!("{approvals}\nMasterAdmission::stock_item(");
    assert!(!stock_approval_problems(
        &second_maker,
        &approvals_tests,
        &stock,
        &stock_tests,
        &review,
        &others,
    )
    .is_empty());

    let child_admission =
        format!("{approvals_tests}\nfn f(p: PreparedStockItem) {{ let _ = MasterAdmission::stock_item(p); }}");
    assert!(!stock_approval_problems(
        &approvals,
        &child_admission,
        &stock,
        &stock_tests,
        &review,
        &others,
    )
    .is_empty());

    for child_prepared in [
        format!("{stock_tests}\nlet _ = PreparedStockItem {{ company, writes }};"),
        format!("{stock_tests}\nimpl From<StockItemWrites> for PreparedStockItem {{ fn from(_: StockItemWrites) -> Self {{ todo!() }} }}"),
    ] {
        assert!(!stock_approval_problems(
            &approvals,
            &approvals_tests,
            &stock,
            &child_prepared,
            &review,
            &others,
        )
        .is_empty());
    }

    for elsewhere_text in [
        "ApprovedImport::confirm_stock_item(prepared, text, marks)",
        "PreparedStockItem::from_draft(draft)",
        "impl From<StockItemWrites> for PreparedStockItem {}",
    ] {
        let mut elsewhere = others.clone();
        elsewhere.push(("src/elsewhere.rs".into(), elsewhere_text.into()));
        assert!(!stock_approval_problems(
            &approvals,
            &approvals_tests,
            &stock,
            &stock_tests,
            &review,
            &elsewhere,
        )
        .is_empty());
    }

    // A second caller of `ask_stock_item`, here or elsewhere, an alias of it,
    // an ask that reads the marks with another parser, and an ask that stamps
    // another refusal than the dialog's.
    let in_others = |source: &str, from: &str, to: &str| {
        let mut mutated = others.clone();
        let entry = (mutated.iter_mut())
            .find(|(path, _)| is_source(path, source))
            .expect("the source is scanned");
        assert_eq!(entry.1.matches(from).count(), 1, "the edit starts once");
        entry.1 = entry.1.replacen(from, to, 1);
        mutated
    };
    let review_path = "src/agent_master_review.rs";
    let approvals_path = "src/tally/approved_import.rs";
    let holder_path = "src/agent_import_approval.rs";
    let mut asks = vec![
        in_others(
            holder_path,
            "\nfn approved(\n",
            "\nfn again() { PendingPostApproval::ask_stock_item(p, t, m, f, b); }\nfn approved(\n",
        ),
        in_others(
            holder_path,
            "\nfn approved(\n",
            "\nfn again() { ApprovedImport::confirm_stock_item(p, t, m, f, b); }\nfn approved(\n",
        ),
        in_others(
            review_path,
            "\n#[cfg(test)]\n#[path",
            "\nfn again(p: PreparedStockItem) { PendingPostApproval::ask_stock_item(p, t, m, f, b); }\n#[cfg(test)]\n#[path",
        ),
        in_others(
            review_path,
            "            super::master_post::stock_company_marks,\n",
            "            |_| Ok(Vec::new()),\n",
        ),
        in_others(
            approvals_path,
            "                .map_err(DialogRefusal::StockItem)\n",
            "                .map_err(|_| DialogRefusal::ENDED_UNANSWERED)\n",
        ),
    ];
    // A second Create made from a draft in the coordinator.
    asks.push(in_others(
        review_path,
        "\n#[cfg(test)]\n#[path",
        "\nfn twice(d: StockItemDraft<'_>) { let _ = PreparedStockItem::from_draft(d); }\n#[cfg(test)]\n#[path",
    ));
    for elsewhere_text in [
        "PendingPostApproval::ask_stock_item(prepared, preview, marks, parse, batch)",
        "let ask = PendingPostApproval::ask_stock_item;",
    ] {
        let mut elsewhere = others.clone();
        elsewhere.push(("src/elsewhere.rs".into(), elsewhere_text.into()));
        asks.push(elsewhere);
    }
    for (at, mutated) in asks.iter().enumerate() {
        let mutated_text = |source: &str, fallback: &str| {
            (mutated.iter())
                .find(|(path, _)| is_source(path, source))
                .map_or(fallback.to_string(), |(_, text)| text.clone())
        };
        assert!(
            !stock_approval_problems(
                &mutated_text(approvals_path, &approvals),
                &approvals_tests,
                &stock,
                &stock_tests,
                &mutated_text(review_path, &review),
                mutated,
            )
            .is_empty(),
            "ask mutation {at}"
        );
    }
    let caller_preview = review.replace(
        "stock_item_review_text(&draft, origin)",
        "Ok::<String, StockItemReviewError>(origin.to_string())",
    );
    assert_ne!(caller_preview, review);
    assert!(!stock_approval_problems(
        &approvals,
        &approvals_tests,
        &stock,
        &stock_tests,
        &caller_preview,
        &others,
    )
    .is_empty());
}

#[test]
fn only_test_files_name_the_seam() {
    let source = repo().join("src-tauri").join("src");
    assert_eq!(seam_users_outside_tests(&source), Vec::<PathBuf>::new());
    let fabricated = tempfile::tempdir().unwrap();
    fs::write(
        fabricated.path().join("agent_import_post_tests.rs"),
        "SCRIPTED_APPROVAL",
    )
    .unwrap();
    assert!(seam_users_outside_tests(fabricated.path()).is_empty());
    fs::write(
        fabricated.path().join("agent_import_post.rs"),
        "use test_seam::ScriptedApproval;",
    )
    .unwrap();
    assert_eq!(seam_users_outside_tests(fabricated.path()).len(), 1);
}

#[test]
fn nothing_sets_cfg_test_for_a_build() {
    let tracked = tracked_files();
    let (examined, problems) = build_configuration_verdict(&tracked, |path| read(path));
    assert_eq!(problems, Vec::<String>::new());
    // A gate that stops finding its files passes vacuously: these are read today.
    for path in [
        ".github/workflows/ci.yml",
        ".github/actions/setup-windows-native/action.yml",
        "src-tauri/build.rs",
        "package.json",
        "scripts/check-no-test-seam.mjs",
        "scripts/package-mcpb.mjs",
        "glama/Dockerfile",
    ] {
        assert!(
            examined.iter().any(|seen| seen == path),
            "the gate must read {path}"
        );
    }
    // ...and every tracked build script and Cargo config, whatever else the selection keeps.
    for path in &tracked {
        let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
        let cargo_config = matches!(name, "config" | "config.toml")
            && (directory == ".cargo" || directory.ends_with("/.cargo"));
        if name == "build.rs" || cargo_config {
            assert!(examined.contains(path), "the gate must read {path}");
        }
    }
}

/// bridge#836: each way of setting `cfg(test)`, in each place a build reads, on a synthetic tree;
/// the whole verdict is asserted, so a rule that stops matching, or starts over-matching, fails.
#[test]
fn every_spelling_and_place_that_sets_cfg_test_is_refused() {
    let verdict = |files: &[(&str, &str)]| {
        let tracked: Vec<String> = files.iter().map(|(path, _)| path.to_string()).collect();
        build_configuration_verdict(&tracked, |path| {
            files
                .iter()
                .find(|(listed, _)| *listed == path)
                .map(|(_, text)| text.to_string())
                .unwrap_or_default()
        })
        .1
    };
    let clean = "name: x\non: push\n";
    for (path, text, setting) in [
        (
            ".github/workflows/x.yml",
            "env:\n  RUSTFLAGS: --cfg test\n",
            "--cfg test",
        ),
        (
            ".github/workflows/x.yml",
            "env:\n  RUSTFLAGS: \"--cfg 'test'\"\n",
            "--cfg test",
        ),
        (
            ".github/workflows/x.yml",
            "env:\n  RUSTFLAGS: --cfg=\"test\"\n",
            "--cfg= test",
        ),
        (
            ".github/workflows/x.yml",
            "env:\n  CARGO_ENCODED_RUSTFLAGS: \"--cfg\\x1ftest\"\n",
            "--cfg test",
        ),
        (
            ".github/workflows/x.yml",
            "env:\n  CARGO_ENCODED_RUSTFLAGS: \"--cfg\u{1f}test\"\n",
            "--cfg test",
        ),
        (
            ".github/workflows/x.yml",
            "run: cargo build --config \"build.rustflags=[\\\"--cfg\\\",\\\"test\\\"]\"\n",
            "--cfg test",
        ),
        (
            ".github/actions/other/action.yml",
            "runs:\n  env:\n    RUSTFLAGS: --cfg test\n",
            "--cfg test",
        ),
        (
            ".cargo/config.toml",
            "[build]\nrustflags = [\n  \"--cfg\",\n  \"test\",\n]\n",
            "--cfg test",
        ),
        (
            "tools/.cargo/config",
            "[build]\nrustflags = [\"--cfg\", \"test\"]\n",
            "--cfg test",
        ),
        (
            "package.json",
            "{\"scripts\": {\"b\": \"RUSTFLAGS='--cfg test' cargo build\"}}\n",
            "--cfg test",
        ),
        (
            "glama/Dockerfile",
            "ENV RUSTFLAGS=\"--cfg test\"\n",
            "--cfg test",
        ),
        (
            "scripts/package-mcpb.mjs",
            "spawn(\"cargo\", [\"build\"], { env: { RUSTFLAGS: \"--cfg test\" } });\n",
            "--cfg test",
        ),
    ] {
        let problems = verdict(&[(path, text), (".github/workflows/ci.yml", clean)]);
        assert_eq!(problems.len(), 1, "{path}: {text:?} -> {problems:?}");
        assert!(
            problems[0].starts_with(&format!("{path} sets cfg(test): {setting}")),
            "{path}: {text:?} -> {problems:?}"
        );
    }
    // A literal `rustc-cfg=test` in a build script is refused twice: as a cfg(test) setting and
    // as a cfg value other than a plain non-test name.
    assert_eq!(
        verdict(&[(
            "tools/x/build.rs",
            "fn main() { println!(\"cargo::rustc-cfg=test\"); }\n"
        )]),
        [
            "tools/x/build.rs sets cfg(test): rustc-cfg=test ); }",
            "tools/x/build.rs emits a cfg not a plain literal: rustc-cfg=test\"); }\n",
        ]
    );
    // A build script's cfg judged by value, and a named build script refused.
    for script in [
        "fn main() { println!(\"cargo:rustc-cfg={}\", \"test\"); }\n",
        "fn main() { let c = \"test\"; println!(\"cargo:rustc-cfg={c}\"); }\n",
        "fn main() { println!(concat!(\"cargo:rustc-cfg\", \"=test\")); }\n",
    ] {
        let problems = verdict(&[("src-tauri/crates/x/build.rs", script)]);
        assert_eq!(problems.len(), 1, "{script:?} -> {problems:?}");
        assert!(problems[0]
            .starts_with("src-tauri/crates/x/build.rs emits a cfg not a plain literal: "));
    }
    // Every TOML spelling of the build-script key (bridge#1399 review, P2 a).
    for manifest in [
        "[package]\nname = \"x\"\nbuild = \"setup.rs\"\n",
        "[package]\nname = \"x\"\n\"build\" = \"setup.rs\"\n",
        "[package]\nname = \"x\"\n'build' = 'setup.rs'\n",
        "package.name = \"x\"\npackage.build = \"setup.rs\"\n",
        "\"package\" . \"build\" = \"setup.rs\"\n",
        "package = { name = \"x\", build = \"setup.rs\" }\n",
        "[ \"package\" ]\nbuild=\"setup.rs\"\n",
    ] {
        assert_eq!(
            verdict(&[("tools/x/Cargo.toml", manifest)]),
            ["tools/x/Cargo.toml names its build script; name it build.rs"],
            "{manifest:?}"
        );
    }
    // A shell joins a word written in pieces (bridge#1399 review, P2 b): each is one setting.
    for text in [
        "run: RUSTFLAGS=\"--cfg te\"st cargo build\n",
        "run: RUSTFLAGS='--cfg te'\"st\" cargo build\n",
        "run: RUSTFLAGS=--cfg\\ te\\st cargo build\n",
        "run: RUSTFLAGS=\"--cfg \\test\" cargo build\n",
        "run: RUSTFLAGS=\"--c\"fg\" test\" cargo build\n",
    ] {
        let problems = verdict(&[(".github/workflows/x.yml", text)]);
        assert_eq!(problems.len(), 1, "{text:?} -> {problems:?}");
        assert!(
            problems[0].starts_with(".github/workflows/x.yml sets cfg(test): --cfg test"),
            "{text:?} -> {problems:?}"
        );
    }
    // What is not a cfg(test) setting, or not a place a build reads, passes.
    assert_eq!(
        verdict(&[
            (".github/workflows/x.yml", "env:\n  RUSTFLAGS: --cfg testing --cfg tests_x --cfg feature=\"test\"\n"),
            ("src-tauri/build.rs", "fn main() { println!(\"cargo:rustc-cfg=shipping\"); println!(\"cargo:rustc-check-cfg=cfg(shipping)\"); }\n"),
            ("tools/x/Cargo.toml", "[package]\nname = \"x\"\nbuild = false\n"),
            ("tools/y/Cargo.toml", "[package]\nname = \"y\"\n[dependencies]\nbuild = \"1.0\"\n"),
            ("tools/z/Cargo.toml", "[package.metadata.x]\nbuild = \"notes\"\n"),
            ("docs/notes.md", "RUSTFLAGS=--cfg test\n"),
            ("scripts/other.sh", "RUSTFLAGS=--cfg test cargo build\n"),
        ]),
        Vec::<String>::new()
    );
}

#[test]
fn every_shipped_build_runs_the_seam_scan() {
    let marker = "bridge-test-approval-seam-5f1c9e7a";
    assert!(read("src-tauri/src/tally/approved_import.rs").contains(&format!("\"{marker}\"")));
    assert!(read("scripts/check-no-test-seam.mjs").contains(&format!("\"{marker}\"")));

    let tauri: serde_json::Value =
        serde_json::from_str(&read("src-tauri/tauri.conf.json")).unwrap();
    assert_eq!(
        tauri["build"]["beforeBundleCommand"],
        "node scripts/check-no-test-seam.mjs --tauri-bundle-hook"
    );

    let package = read("scripts/package-mcpb.mjs");
    let scan = package
        .find("assertNoTestSeam([sourceBinary]);")
        .expect("package-mcpb scans the binary");
    let stage = package
        .find("await cp(sourceBinary, destination);")
        .expect("package-mcpb stages the binary");
    assert!(
        scan < stage,
        "package-mcpb must scan the binary before staging it"
    );

    let ci = read(".github/workflows/ci.yml");
    for invocation in [
        "node scripts/check-no-test-seam.mjs --test-harness\n",
        "node scripts/check-no-test-seam.mjs --test-harness --release",
        "node scripts/check-no-test-seam.mjs \"src-tauri/target/release/bridge$ext\" \"src-tauri/target/release/bridge_mcp$ext\"",
        "node scripts/check-no-test-seam.mjs src-tauri/target/release/bundle/macos",
    ] {
        assert!(ci.contains(invocation), "ci.yml must run `{}`", invocation.trim());
    }
    assert!(read(".github/workflows/release-mcpb-preview.yml").contains(
        "node scripts/check-no-test-seam.mjs src-tauri/target/release/${{ matrix.binary }}"
    ));
}

/// Problems with who may make the totals form of a post's preview (#1832): a
/// batch is shown it only after its box with the voucher lines did not fit the
/// screen, and only the approvals holder remembers that, so no other module
/// names it. `others` is every other source file of the crate that is not a
/// test file, as (name, text).
fn totals_form_problems(post: &str, approval: &str, others: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, text) in others {
        if text.contains("TotalsOnly") {
            problems.push(format!("{name} must not name PreviewForm::TotalsOnly"));
        }
    }
    let made =
        "            PreviewForm::TotalsOnly\n        } else {\n            PreviewForm::Listed";
    if approval.matches(made).count() != 1 {
        problems.push("expected the one place that makes PreviewForm::TotalsOnly".into());
    }
    // Its variant, its doc comment and its one maker: no `Self::TotalsOnly`,
    // no glob import, no second maker.
    if approval.matches("TotalsOnly").count() != 3 || approval.contains("PreviewForm::*") {
        problems
            .push("TotalsOnly is named in its definition, its doc and its one maker only".into());
    }
    // The note that remembers a batch is given only to a dialog asking the
    // listed form of a batch, so the totals form can never note itself.
    let given = "(form == PreviewForm::Listed && preview_lists_vouchers)\n                                .then(|| self.post_approvals.note_listed_did_not_fit(batch_id)),";
    if post.matches(given).count() != 1 {
        problems.push("the note must be given only for a batch's listed form".into());
    }
    problems
}

/// The runtime's company check of a stock approval (#1381): before any
/// request, a stock item for another company is refused.
const STOCK_COMPANY_CHECK: &str =
    "                                super::approved_import::AdmittedWrites::StockItem(stock) => {
                                    stock.company() == &identity
                                }";

/// A stock approval keeps the batch it was born with: only a ledger approval
/// is bound here.
const BOUND_TO_BATCH: &str = "    pub(crate) fn bound_to_batch(mut self, batch_id: &str) -> Self {
        if let ApprovedKind::Masters(masters) = &mut self.kind {
            if let MasterWrites::Ledgers(ledgers) = &mut masters.writes {
                ledgers.batch_id = Some(batch_id.to_string());
            }
        }
        self
    }";

/// Only the tally layer makes a queued stock item, from the queue's own reads.
const QUEUED_STOCK_ITEM_NEW: &str = "impl<'a> QueuedStockItem<'a> {
    pub(super) fn new(";

/// The queue's stock reads are sized from the binding marks answer, by the
/// approval's own parser.
const STOCK_READ_CALL: &str = "masters::read_stock_item_admission(
                                            &reads,
                                            &identity,
                                            &binding_marks.text,
                                            admission.parse_marks(),
                                            &mut evidence,
                                        ))";

/// The queued stock item gets the binding marks, then the aim marks.
const QUEUED_STOCK_ITEM_CALL: &str = "super::approved_import::QueuedStockItem::new(
                                    admission,
                                    &stock.0,
                                    &stock.1,
                                    &stock.2,
                                    &binding_marks.text,
                                    &before_marks.text,
                                ),";

fn stock_queue_problems(
    approvals: &str,
    runtime: &str,
    runtime_masters: &str,
    others: &[(String, String)],
) -> Vec<String> {
    let mut problems = Vec::new();
    let post = runtime
        .find("async fn post_approved_import<")
        .map_or("", |start| &runtime[start..]);
    match (
        runtime.matches(STOCK_COMPANY_CHECK).count(),
        post.find(STOCK_COMPANY_CHECK),
        post.find("observe_read_boundary(&reads)"),
    ) {
        (1, Some(check), Some(request)) if check < request => {}
        _ => problems.push("the stock company check must come once, before any request".into()),
    }
    for (pin, label) in [
        (
            BOUND_TO_BATCH,
            "bound_to_batch that leaves a stock approval",
        ),
        (QUEUED_STOCK_ITEM_NEW, "tally-only queued stock maker"),
    ] {
        if approvals.matches(pin).count() != 1 {
            problems.push(format!("expected one {label}"));
        }
    }
    // No literal by name, and one in its maker.
    if approvals.matches("QueuedStockItem {").count() != 0
        || approvals
            .matches("Self {\n            prepared: &admission.prepared,")
            .count()
            != 1
    {
        problems.push("QueuedStockItem must be built only by its maker".into());
    }
    let renders = others
        .iter()
        .map(|(_, text)| text.matches("render_stock_item_create(&").count())
        .sum::<usize>();
    if renders != 1 || approvals.matches(STOCK_ITEM_ADMISSION).count() != 1 {
        problems.push("a stock item must be rendered once, in MasterAdmission::stock_item".into());
    }
    for forbidden in ["post_probe_xml(", "acquire_wire("] {
        if runtime_masters.contains(forbidden) {
            problems.push(format!("`{forbidden}` in runtime_masters.rs"));
        }
    }
    for (pin, label) in [
        (STOCK_READ_CALL, "stock read sized from the binding marks"),
        (
            QUEUED_STOCK_ITEM_CALL,
            "queued stock item with binding then aim marks",
        ),
    ] {
        if runtime.matches(pin).count() != 1 {
            problems.push(format!("expected one {label}"));
        }
    }
    // Only the queue makes a queued stock item, and only the stock recheck
    // admits one: once, in `recheck_stock_item_for_dispatch`.
    for (needle, allowed) in [
        ("QueuedStockItem::new(", &["src/tally/runtime.rs"][..]),
        (
            "QueuedAdmission::StockItem",
            &[
                "src/tally/runtime.rs",
                "src/tally/approved_import.rs",
                "src/agent_master_post.rs",
            ][..],
        ),
    ] {
        let named: usize = others
            .iter()
            .filter(|(path, _)| !allowed.iter().any(|owner| is_source(path, owner)))
            .map(|(_, text)| text.matches(needle).count())
            .sum();
        let in_runtime: usize = others
            .iter()
            .filter(|(path, _)| is_source(path, "src/tally/runtime.rs"))
            .map(|(_, text)| text.matches(needle).count())
            .sum();
        if named != 0 || in_runtime != 1 {
            problems.push(format!("`{needle}` must be named only by the queue"));
        }
    }
    let posts: Vec<&str> = (others.iter())
        .filter(|(path, _)| is_source(path, "src/agent_master_post.rs"))
        .map(|(_, text)| text.as_str())
        .collect();
    let admits = |text: &str| text.matches("QueuedAdmission::StockItem").count();
    let recheck = |text| fn_body(text, "fn recheck_stock_item_for_dispatch(");
    if posts.len() != 1 || admits(posts[0]) != 1 || admits(recheck(posts[0])) != 1 {
        problems.push("the stock recheck must admit a queued stock item once, itself".into());
    }
    // The variant is named in full, so the counts above see every use: no
    // import of the variants, no alias of the type and no impl of it outside
    // its file.
    for (path, text) in others {
        let aliased = [
            "QueuedAdmission::{",
            "QueuedAdmission::*",
            "QueuedAdmission as ",
        ]
        .iter()
        .any(|form| text.contains(form))
            || text.lines().any(|line| {
                line.trim_start().starts_with("type ") && line.contains("QueuedAdmission")
            });
        let implemented = !is_source(path, "src/tally/approved_import.rs")
            && impl_lines_naming(text, "QueuedAdmission") != 0;
        if aliased || implemented {
            problems.push(format!("{path} reaches QueuedAdmission by another name"));
        }
    }
    if runtime.matches("read_stock_item_admission(").count() != 1 {
        problems.push("the queue reads a stock approval's reads by one call".into());
    }
    problems
}

/// The text of the function that `signature` begins, to its closing brace at
/// column one; empty if `source` has no such function.
fn fn_body<'a>(source: &'a str, signature: &str) -> &'a str {
    source.find(signature).map_or("", |start| {
        let rest = &source[start..];
        &rest[..rest.find("\n}\n").map_or(rest.len(), |end| end + 3)]
    })
}

#[test]
fn the_queue_reads_a_stock_approval_for_its_own_company_and_never_rebinds_it() {
    let approvals = read("src-tauri/src/tally/approved_import.rs");
    let runtime = read("src-tauri/src/tally/runtime.rs");
    let runtime_masters = read("src-tauri/src/tally/runtime_masters.rs");
    // The approvals holder too: no queued stock item is named there either.
    let mut others = other_sources();
    others.push((
        "src-tauri/src/agent_import_approval.rs".into(),
        read("src-tauri/src/agent_import_approval.rs"),
    ));
    assert_eq!(
        stock_queue_problems(&approvals, &runtime, &runtime_masters, &others),
        Vec::<String>::new()
    );
    let unchecked = runtime.replace(
        STOCK_COMPANY_CHECK,
        "                                super::approved_import::AdmittedWrites::StockItem(_) => true,",
    );
    let rebinds = approvals.replace(
        "            if let MasterWrites::Ledgers(ledgers) = &mut masters.writes {
                ledgers.batch_id = Some(batch_id.to_string());
            }",
        "            match &mut masters.writes {
                MasterWrites::Ledgers(ledgers) => ledgers.batch_id = Some(batch_id.to_string()),
                MasterWrites::StockItem(stock) => stock.batch_id = batch_id.to_string(),
            }",
    );
    let widened = approvals.replace(
        QUEUED_STOCK_ITEM_NEW,
        &QUEUED_STOCK_ITEM_NEW.replace("pub(super)", "pub(crate)"),
    );
    let public = approvals.replace(
        QUEUED_STOCK_ITEM_NEW,
        &QUEUED_STOCK_ITEM_NEW.replace("pub(super)", "pub"),
    );
    for mutated in [&unchecked, &rebinds, &widened, &public] {
        assert!(
            *mutated != runtime && *mutated != approvals,
            "the mutation changed nothing"
        );
    }
    let mut rendered_again = others.clone();
    rendered_again.push((
        "src/elsewhere.rs".into(),
        "let _ = render_stock_item_create(&prepared);".into(),
    ));
    let aim_sized = runtime.replace(
        STOCK_READ_CALL,
        &STOCK_READ_CALL.replace("&binding_marks.text,", "&before_marks.text,"),
    );
    let other_parser = runtime.replace(
        STOCK_READ_CALL,
        &STOCK_READ_CALL.replace("admission.parse_marks(),", "stock_company_marks,"),
    );
    let swapped = runtime.replace(
        QUEUED_STOCK_ITEM_CALL,
        &QUEUED_STOCK_ITEM_CALL
            .replace("&binding_marks.text,", "&aim,")
            .replace("&before_marks.text,", "&binding_marks.text,")
            .replace("&aim,", "&before_marks.text,"),
    );
    for mutated in [&aim_sized, &other_parser, &swapped] {
        assert_ne!(*mutated, runtime, "the mutation changed nothing");
    }
    let mut made_elsewhere = others.clone();
    made_elsewhere.push((
        "src/elsewhere.rs".into(),
        "let _ = QueuedStockItem::new(a, c, g, u, b, m);".into(),
    ));
    let mut admitted_elsewhere = others.clone();
    admitted_elsewhere.push((
        "src-tauri/src/agent_master_post.rs".into(),
        "let QueuedAdmission::StockItem(stock) = queued else { todo!() };".into(),
    ));
    let in_the_holder = |needle: &str| {
        let mut mutated = others.clone();
        let holder = mutated
            .iter_mut()
            .find(|(path, _)| is_source(path, "src/agent_import_approval.rs"))
            .expect("the approvals holder is scanned");
        holder.1.push_str(needle);
        mutated
    };
    let made_in_holder = in_the_holder("\nfn f() { QueuedStockItem::new(a, c, g, u, b, m); }");
    let admitted_in_holder = in_the_holder("\nfn f() { let QueuedAdmission::StockItem(s) = q; }");
    let mut runtime_elsewhere = others.clone();
    runtime_elsewhere.push((
        "src-tauri/src/agent/runtime.rs".into(),
        "let _ = QueuedStockItem::new(a, c, g, u, b, m);".into(),
    ));
    // Another file admitting a queued stock item, or reaching the variant by
    // an import, an alias or an impl of its own.
    let mut aliases = Vec::new();
    for text in [
        "let QueuedAdmission::StockItem(stock) = queued else { todo!() };",
        "use crate::tally::approved_import::QueuedAdmission::{StockItem};",
        "use crate::tally::approved_import::QueuedAdmission::*;",
        "use crate::tally::approved_import::QueuedAdmission as Queued;",
        "type Queued<'a> = crate::tally::approved_import::QueuedAdmission<'a>;",
        "impl<'a> QueuedAdmission<'a> { fn f(self) { let Self::StockItem(_) = self; } }",
    ] {
        let mut mutated = others.clone();
        mutated.push(("src-tauri/src/agent_master_tools.rs".into(), text.into()));
        aliases.push(mutated);
    }
    let read_twice = runtime.replacen(
        "masters::read_stock_item_admission(",
        "masters::read_stock_item_admission(&reads, &identity, &before_marks.text, p, &mut e);\nmasters::read_stock_item_admission(",
        1,
    );
    assert_ne!(read_twice, runtime, "the mutation changed nothing");
    for mutated in &aliases {
        assert!(!stock_queue_problems(&approvals, &runtime, &runtime_masters, mutated).is_empty());
    }
    assert!(!stock_queue_problems(&approvals, &read_twice, &runtime_masters, &others).is_empty());
    let posts = format!("{runtime_masters}\nfn f() {{ wire.post_probe_xml(x); }}");
    let locks = format!("{runtime_masters}\nfn f() {{ client.acquire_wire(); }}");
    for (approvals, runtime, runtime_masters, others) in [
        (&approvals, &unchecked, &runtime_masters, &others),
        (&rebinds, &runtime, &runtime_masters, &others),
        (&widened, &runtime, &runtime_masters, &others),
        (&public, &runtime, &runtime_masters, &others),
        (&approvals, &runtime, &runtime_masters, &rendered_again),
        (&approvals, &runtime, &posts, &others),
        (&approvals, &runtime, &locks, &others),
        (&approvals, &aim_sized, &runtime_masters, &others),
        (&approvals, &other_parser, &runtime_masters, &others),
        (&approvals, &swapped, &runtime_masters, &others),
        (&approvals, &runtime, &runtime_masters, &made_elsewhere),
        (&approvals, &runtime, &runtime_masters, &admitted_elsewhere),
        (&approvals, &runtime, &runtime_masters, &made_in_holder),
        (&approvals, &runtime, &runtime_masters, &admitted_in_holder),
        (&approvals, &runtime, &runtime_masters, &runtime_elsewhere),
    ] {
        assert!(!stock_queue_problems(approvals, runtime, runtime_masters, others).is_empty());
    }
}

/// The stock recheck's token: debug only, private fields, so no copy, default,
/// clone or deserialized value of it can exist.
const STOCK_TOKEN: &str = "#[must_use]
#[derive(Debug)]
pub(super) struct StockItemRecheckPassed {";

/// The token's fields, each private.
const STOCK_TOKEN_FIELDS: &str =
    "create_sha256: String, pre_image: PreImage, marks: Vec<MasterMark>, batch_id: String,";

/// Problems with how the stock recheck's token is made and spent: one literal,
/// in `recheck_stock_item_for_dispatch`; one spend, and one stock intent
/// append, in `record_stock_item_intent`. `sources` is every non-test source,
/// as [`other_sources`] gives them.
fn stock_token_problems(sources: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    let text_of = |source: &str| {
        let found = sources.iter().find(|(path, _)| is_source(path, source));
        found.map_or(String::new(), |(_, text)| text.clone())
    };
    let (post, journal) = (
        text_of("src/agent_master_post.rs"),
        text_of("src/agent_master_stock_item_journal.rs"),
    );
    let fields = post.find(STOCK_TOKEN).map(|start| {
        let rest = &post[start + STOCK_TOKEN.len()..];
        let body = &rest[..rest.find("\n}\n").unwrap_or(rest.len())];
        (body.lines())
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("//"))
            .collect::<Vec<_>>()
            .join(" ")
    });
    let attributes = attributes_above(&post, "pub(super) struct StockItemRecheckPassed {");
    if post.matches(STOCK_TOKEN).count() != 1
        || fields.as_deref() != Some(STOCK_TOKEN_FIELDS)
        || attributes != ["#[must_use]", "#[derive(Debug)]"]
    {
        problems.push("the token's derive line and private fields are pinned".into());
    }
    // Its one inherent impl holds one fn, which consumes it and builds none.
    let methods = fn_body(&post, "impl StockItemRecheckPassed {");
    let spend = "    pub(super) fn into_intent_parts(self) -> (String, PreImage, Vec<MasterMark>, String) {";
    if methods.matches("fn ").count() != 1 || !methods.contains(spend) || methods.contains("Self") {
        problems.push("the token's impl holds only `into_intent_parts`".into());
    }
    let count = |needle: &str| -> usize {
        sources
            .iter()
            .map(|(_, text)| text.matches(needle).count())
            .sum()
    };
    let impls: usize = (sources.iter())
        .map(|(_, text)| impl_lines_naming(text, "StockItemRecheckPassed"))
        .sum();
    if impls != 1 {
        problems.push("one inherent impl of the token, and no trait impl".into());
    }
    let token = "StockItemRecheckPassed";
    let literals: usize = (sources.iter())
        .map(|(_, text)| literals_of(text, token))
        .sum();
    // An import or type alias may be split across lines, so each is looked
    // for in the text with its whitespace flattened, as
    // `held_stock_item_aliases` does: a type alias is a `type` item, to its
    // `;`, that names the token.
    let aliased = (sources.iter()).any(|(_, text)| {
        let flat = flat(text);
        flat.contains(&format!("{token} as "))
            || (flat.match_indices("type ")).any(|(at, _)| {
                let item = &flat[at..];
                let item = &item[..item.find(';').unwrap_or(item.len())];
                let word = at == 0 || flat[..at].ends_with([' ', '{', '(', ';']);
                word && item.contains(token)
            })
    });
    let mint = fn_body(&post, "fn recheck_stock_item_for_dispatch(");
    // Its one literal, after the digest of the bytes the POST sends is required.
    let digest = "sent_digest(stock.prepared(), stock.xml_sha256())?;";
    if literals != 1
        || aliased
        || literals_of(mint, token) != 1
        || mint.matches(digest).count() != 1
    {
        problems.push("the token is built once, in recheck_stock_item_for_dispatch".into());
    }
    // The existing recheck, run once as a statement whose refusal returns.
    let call = "\n    recheck_stock_item_admission(StockItemRecheckInput {\n";
    let returns = mint.find(call).is_some_and(|at| {
        let close = mint[at..].find("\n    })").map_or(0, |end| at + end);
        mint[close..].starts_with("\n    })?;\n")
    });
    if mint.matches(call).count() != 1 || !returns {
        problems.push("the mint runs the stock recheck once and returns its refusal".into());
    }
    let writer = fn_body(&journal, "fn record_stock_item_intent(");
    for (needle, in_writer) in [
        ("into_intent_parts(", "passed.into_intent_parts()"),
        (
            "append_kind_intent::<StockItemBatch>",
            "append_kind_intent::<StockItemBatch>(data_dir, lock, intent)",
        ),
    ] {
        let calls = count(needle) - count(&format!("fn {needle}"));
        if calls != 1 || writer.matches(in_writer).count() != 1 {
            problems.push(format!(
                "`{needle}` is called once, by the stock intent writer"
            ));
        }
    }
    problems
}

/// The lines above `item` in `source`, back over blank lines and doc and line
/// comments to the end of the item before it (a line ending `}` or `;` once
/// any trailing line comment is cut off), comments left out: its attributes,
/// each line of a multi-line one too, and one a blank line separates still
/// among them. An attribute line with a trailing comment is kept whole.
fn attributes_above<'a>(source: &'a str, item: &str) -> Vec<&'a str> {
    let start = source.find(item).unwrap_or(0);
    // The code of a line: up to a `//` outside a string literal. A quote
    // char literal is blanked first, at the same length. A raw string that
    // holds a `"` is not told apart; no attribute this pins has one.
    let code = |line: &str| {
        let (mut quoted, mut escaped) = (false, false);
        let blanked = line.replace("'\\\"'", "'__'").replace("'\"'", "'_'");
        let bytes = blanked.as_bytes();
        let cut = (0..bytes.len()).find(|&at| {
            let byte = bytes[at];
            if quoted {
                quoted = escaped || byte != b'"';
                escaped = !escaped && byte == b'\\';
                return false;
            }
            quoted = byte == b'"';
            byte == b'/' && bytes.get(at + 1) == Some(&b'/')
        });
        line[..cut.unwrap_or(line.len())].trim_end().to_owned()
    };
    let mut above = (source[..start].lines().rev().map(str::trim))
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .take_while(|line| !code(line).ends_with('}') && !code(line).ends_with(';'))
        .collect::<Vec<_>>();
    above.reverse();
    above
}

/// How many times `name` is followed by `{`, whitespace allowed, in `text`,
/// but not as the name a struct, an impl or a return type gives: its literals
/// and patterns.
fn literals_of(text: &str, name: &str) -> usize {
    (text.match_indices(name))
        .filter(|(at, _)| {
            let before = text[..*at].trim_end();
            text[at + name.len()..].trim_start().starts_with('{')
                && !["struct", "impl", "->"]
                    .iter()
                    .any(|word| before.ends_with(word))
        })
        .count()
}

#[test]
fn the_stock_recheck_token_is_made_once_and_spent_once_by_the_writer() {
    let sources = other_sources();
    assert_eq!(stock_token_problems(&sources), Vec::<String>::new());
    let edit = |source: &str, from: &str, to: &str| {
        let mut mutated = sources.clone();
        let entry = (mutated.iter_mut())
            .find(|(path, _)| is_source(path, source))
            .expect("the source is scanned");
        assert_eq!(entry.1.matches(from).count(), 1, "the edit starts once");
        entry.1 = entry.1.replacen(from, to, 1);
        mutated
    };
    let post = "src/agent_master_post.rs";
    let journal = "src/agent_master_stock_item_journal.rs";
    let derive = "#[derive(Debug)]\npub(super) struct StockItemRecheckPassed {";
    let mut mutations = Vec::new();
    for derived in [
        "Debug, Clone",
        "Debug, Default",
        "Debug, Clone, Copy",
        "Debug, Deserialize",
    ] {
        let to = derive.replace("Debug", derived);
        mutations.push(edit(post, derive, &to));
    }
    // A derive above the pinned two, after the doc comment or before it, with
    // blank lines between or none.
    let token = "#[must_use]\n#[derive(Debug)]\npub(super) struct StockItemRecheckPassed {";
    for above in [
        "#[derive(Clone)]",
        "#[cfg_attr(test, derive(Clone))]",
        // A trailing comment that ends in `;` is not the end of an item.
        "#[derive(Clone)] // x;",
        "#[derive(Clone)] // }",
    ] {
        mutations.push(edit(post, token, &format!("{above}\n{token}")));
    }
    let doc = "/// Proof that the queue's stock recheck passed";
    // An item above whose string holds `//` still ends there.
    let url = edit(
        post,
        doc,
        &format!("const URL: &str = \"http://x\";\n{doc}"),
    );
    assert_eq!(stock_token_problems(&url), Vec::<String>::new());
    for above in [
        "#[derive(Clone)]\n",
        "#[derive(Clone)]\n\n",
        "#[derive(Clone)]\n\n\n",
        "#[cfg_attr(test, derive(Clone))]\n\n",
    ] {
        mutations.push(edit(post, doc, &format!("{above}{doc}")));
    }
    // A second literal: through `Self` in its impl, without the space, through
    // a type alias and through an import alias.
    let fields = "create_sha256: String::new(), pre_image: todo!(), marks: Vec::new(), batch_id: String::new()";
    let methods = "impl StockItemRecheckPassed {\n";
    let again = format!("{methods}    fn again() -> Self {{ Self {{ {fields} }} }}\n");
    mutations.push(edit(post, methods, &again));
    for forged in [
        format!("fn forge() -> anyhow::Result<StockItemRecheckPassed> {{ Ok(StockItemRecheckPassed{{ {fields} }}) }}"),
        format!("type Proof = StockItemRecheckPassed;\nfn forge() -> anyhow::Result<Proof> {{ Ok(Proof {{ {fields} }}) }}"),
        format!("use self::StockItemRecheckPassed as Proof;\nfn forge() -> anyhow::Result<Proof> {{ Ok(Proof {{ {fields} }}) }}"),
        // The import alias split across lines.
        format!("use self::StockItemRecheckPassed\n    as Proof;\nfn forge() -> anyhow::Result<Proof> {{ Ok(Proof {{ {fields} }}) }}"),
        // The type alias split across lines.
        format!("type Proof =\n    StockItemRecheckPassed;\nfn forge() -> anyhow::Result<Proof> {{ Ok(Proof {{ {fields} }}) }}"),
    ] {
        let anchor = "\n/// The digest of `prepared`'s writes";
        mutations.push(edit(post, anchor, &format!("\n{forged}{anchor}")));
    }
    // The existing recheck's refusal discarded.
    let text = &sources
        .iter()
        .find(|(path, _)| is_source(path, post))
        .unwrap()
        .1;
    let start = text
        .find("    recheck_stock_item_admission(StockItemRecheckInput {\n        prepared: stock")
        .unwrap();
    let call = &text[start..start + text[start..].find("})?;").unwrap() + "})?;".len()];
    let discarded = format!("    let _ = {}", call.trim_start()).replace("})?;", "});");
    mutations.push(edit(post, call, &discarded));
    let manual =
        "\nimpl Clone for StockItemRecheckPassed { fn clone(&self) -> Self { todo!() } }\n";
    mutations.push(edit(
        post,
        "\n/// The digest of `prepared`'s writes",
        &format!("{manual}/// The digest of `prepared`'s writes"),
    ));
    mutations.push(edit(
        post,
        "    create_sha256: String,",
        "    pub(super) create_sha256: String,",
    ));
    // The digest check dropped from the mint.
    mutations.push(edit(
        post,
        "    let create_sha256 = sent_digest(stock.prepared(), stock.xml_sha256())?;",
        "    let create_sha256 = stock.xml_sha256().to_owned();",
    ));
    // A second mint, in the standalone recheck.
    mutations.push(edit(
        post,
        "    runtime\n        .read_and_recheck_stock_item(",
        "    let _ = StockItemRecheckPassed { create_sha256, pre_image, marks, batch_id };\n    runtime\n        .read_and_recheck_stock_item(",
    ));
    // A second spend, and a second stock intent append, beside the writer.
    for added in [
        "fn spend(p: StockItemRecheckPassed) { let _ = p.into_intent_parts(); }",
        "fn again(i: MasterDispatchIntent) { append_kind_intent::<StockItemBatch>(d, l, i); }",
    ] {
        mutations.push(edit(
            journal,
            "\n#[cfg(test)]\n#[path",
            &format!("\n{added}\n#[cfg(test)]\n#[path"),
        ));
    }
    for (at, mutated) in mutations.iter().enumerate() {
        assert!(!stock_token_problems(mutated).is_empty(), "mutation {at}");
    }
}

/// `text` with each run of whitespace made one space, so a call or a
/// signature split across lines reads as one line.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` with all its whitespace removed, so a call reads the same however
/// it is spaced or split.
fn squashed(text: &str) -> String {
    text.split_whitespace().collect()
}

/// How many times `text` uses a `spend`: the identifier after a `.` or a `:`,
/// whitespace allowed between (a method call, or a path to one, called or
/// not), or directly followed by `(` and not after `fn` (a bare call). A
/// definition `fn spend(` is not a use, and neither is the word in prose.
fn spend_uses(text: &str) -> usize {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    (text.match_indices("spend"))
        .filter(|(at, word)| {
            let (before, after) = (&text[..*at], &text[at + word.len()..]);
            let bounded = !before.ends_with(ident) && !after.starts_with(ident);
            let before = before.trim_end();
            let reached = before.ends_with('.') || before.ends_with(':');
            let called = after.starts_with('(') && !before.ends_with("fn");
            bounded && (reached || called)
        })
        .count()
}

/// `Redemption::spend`, which spends the approval the call took: its own batch
/// and id, no other.
const REDEMPTION_SPEND: &str = "pub(super) fn spend(&self) -> Result<(), UnderLockRefusal> { self.approvals.spend(&self.batch_id, self.id) }";

/// The stock intent writer's signature: it takes the redemption, and no spend
/// of the caller's.
const STOCK_WRITER_SIGNATURE: &str = "fn record_stock_item_intent( data_dir: &Path, lock: &ExclusiveAdmission, batch: &StockItemBatch, passed: StockItemRecheckPassed, redemption: &Redemption<'_>, ) -> Result<RecordedIntent, StockIntentRefusal> {";

/// Problems with how a stock approval is spent: `Redemption::spend` spends its
/// own batch and id; the stock intent writer takes a redemption, refuses one of
/// another batch, and spends it once, after the journal's admission and before
/// the sidecar; and no other source spends an approval but the two posts that
/// spend theirs by id. `approval` is the approvals holder, and `sources` every
/// other non-test source, as [`other_sources`] gives them.
fn stock_spend_problems(approval: &str, sources: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    if squashed(approval)
        .matches(&squashed(REDEMPTION_SPEND))
        .count()
        != 1
        || spend_uses(approval) != 1
    {
        problems.push("`Redemption::spend` spends its own batch and id, through the holder".into());
    }
    let text_of = |source: &str| {
        let found = sources.iter().find(|(path, _)| is_source(path, source));
        found.map_or(String::new(), |(_, text)| squashed(text))
    };
    // The writer's body is cut at its closing brace before it is flattened.
    let journal = (sources.iter())
        .find(|(path, _)| is_source(path, "src/agent_master_stock_item_journal.rs"))
        .map_or("", |(_, text)| text.as_str());
    let writer = flat(fn_body(journal, "fn record_stock_item_intent("));
    let writer = writer.as_str();
    let spend = "redemption.spend().map_err(Refused)?;";
    let batch = "if batch_id != batch.batch_id || redemption.batch_id() != batch.batch_id { return Err(StockIntentRefusal::OtherBatch); }";
    let at = |needle: &str| {
        (writer.matches(needle).count() == 1)
            .then(|| writer.find(needle))
            .flatten()
    };
    let order = [
        at(batch),
        at(".check_intent_admissible(&current.batch, &marks)"),
        at(spend),
        at("write_pre_image("),
    ];
    let ordered =
        order.iter().all(Option::is_some) && order.windows(2).all(|pair| pair[0] < pair[1]);
    if !writer.starts_with(STOCK_WRITER_SIGNATURE) || spend_uses(writer) != 1 || !ordered {
        problems.push(
            "the stock writer takes a redemption, checks its batch, and spends it once, \
             after the admission and before the sidecar"
                .into(),
        );
    }
    let spend_call = squashed(spend);
    // Every spend in the other sources, a call or a path to one: the
    // writer's, and the two posts'.
    let pinned = [
        (
            "src/agent_import_post.rs",
            ".post_approvals.spend(batch_id,id)",
        ),
        (
            "src/agent_master_tools.rs",
            "self.post_approvals.spend(&batch.batch_id,approval)",
        ),
        (
            "src/agent_master_stock_item_journal.rs",
            spend_call.as_str(),
        ),
    ];
    let all: usize = sources.iter().map(|(_, text)| spend_uses(text)).sum();
    if all != pinned.len()
        || pinned
            .iter()
            .any(|(source, call)| text_of(source).matches(call).count() != 1)
    {
        problems.push("an approval is spent only by the writer and the two posts".into());
    }
    problems
}

#[test]
fn a_stock_approval_is_spent_only_through_its_redemption_by_the_writer() {
    let approval = read("src-tauri/src/agent_import_approval.rs");
    let sources = other_sources();
    assert_eq!(
        stock_spend_problems(&approval, &sources),
        Vec::<String>::new()
    );
    let edit = |source: &str, from: &str, to: &str| {
        let mut mutated = sources.clone();
        let entry = (mutated.iter_mut())
            .find(|(path, _)| is_source(path, source))
            .expect("the source is scanned");
        assert_eq!(entry.1.matches(from).count(), 1, "the edit starts once");
        entry.1 = entry.1.replacen(from, to, 1);
        mutated
    };
    let journal = "src/agent_master_stock_item_journal.rs";
    let spend = "    redemption.spend().map_err(Refused)?;\n";
    let admissible = "    journal\n        .check_intent_admissible(";
    let mut mutations = vec![
        // The caller's spend back beside the redemption, or in its place.
        edit(
            journal,
            "    redemption: &Redemption<'_>,\n",
            "    redemption: &Redemption<'_>,\n    spend: impl FnOnce() -> Result<(), UnderLockRefusal>,\n",
        ),
        edit(journal, "redemption.spend()", "spend()"),
        // Spent twice, or not at all.
        edit(journal, spend, &format!("{spend}{spend}")),
        edit(journal, spend, ""),
        // The redemption's batch left unchecked.
        edit(journal, " || redemption.batch_id() != batch.batch_id", ""),
        // A second spend beside the writer, as a call and as a path.
        edit(
            journal,
            "\n#[cfg(test)]\n#[path",
            "\nfn again(r: &Redemption<'_>) { let _ = r.spend(); }\n#[cfg(test)]\n#[path",
        ),
        edit(
            journal,
            "\n#[cfg(test)]\n#[path",
            "\nfn again(r: Option<&Redemption<'_>>) { r.map(Redemption::spend); }\n#[cfg(test)]\n#[path",
        ),
        // A second spend beside the writer, spaced or split so no `spend(`
        // or `::spend` is in its text, and as a spaced path that is called.
        edit(
            journal,
            "\n#[cfg(test)]\n#[path",
            "\nfn again(r: &Redemption<'_>) { let _ = r.spend\n(); }\n#[cfg(test)]\n#[path",
        ),
        edit(
            journal,
            "\n#[cfg(test)]\n#[path",
            "\nfn again(r: Option<&Redemption<'_>>) { r.map(Redemption :: spend); }\n#[cfg(test)]\n#[path",
        ),
        edit(
            journal,
            "\n#[cfg(test)]\n#[path",
            "\nfn again(r: &Redemption<'_>) { let _ = Redemption :: spend(r); }\n#[cfg(test)]\n#[path",
        ),
        // A second spend in the writer itself, split across lines.
        edit(
            journal,
            spend,
            &format!("{spend}    let _ = redemption.spend\n    ();\n"),
        ),
        // A spend in another source, split across lines, before or after
        // its parentheses.
        edit(
            "src/agent_master_post.rs",
            "\n/// The digest of `prepared`'s writes",
            "\nfn again(r: &super::approval::Redemption<'_>) { let _ = r\n    .spend(); }\n/// The digest of `prepared`'s writes",
        ),
        edit(
            "src/agent_master_post.rs",
            "\n/// The digest of `prepared`'s writes",
            "\nfn again(r: &super::approval::Redemption<'_>) { let _ = r.spend\n    (); }\n/// The digest of `prepared`'s writes",
        ),
        // The ledger post's spend of another approval.
        edit(
            "src/agent_master_tools.rs",
            ".spend(&batch.batch_id, approval)",
            ".spend(&batch.batch_id, Uuid::nil())",
        ),
    ];
    // The spend moved after the sidecar is written, or before the admission.
    let moved = |to: &str| {
        let without = edit(journal, spend, "");
        let mut mutated = without.clone();
        let entry = (mutated.iter_mut())
            .find(|(path, _)| is_source(path, journal))
            .unwrap();
        entry.1 = entry.1.replacen(to, &format!("{spend}{to}"), 1);
        assert_ne!(mutated, without, "the move changed nothing");
        mutated
    };
    mutations.push(moved("    let intent = MasterDispatchIntent::new("));
    mutations.push(moved(admissible));
    for (at, mutated) in mutations.iter().enumerate() {
        assert_ne!(mutated, &sources, "mutation {at} changed nothing");
        assert!(
            !stock_spend_problems(&approval, mutated).is_empty(),
            "mutation {at}"
        );
    }
    // `Redemption::spend` spending another id, or another batch.
    for (from, to) in [
        (
            "self.approvals.spend(&self.batch_id, self.id)",
            "self.approvals.spend(&self.batch_id, Uuid::nil())",
        ),
        (
            "self.approvals.spend(&self.batch_id, self.id)",
            "self.approvals.spend(\"other\", self.id)",
        ),
    ] {
        assert_eq!(approval.matches(from).count(), 1, "the edit starts once");
        let mutated = approval.replacen(from, to, 1);
        assert!(!stock_spend_problems(&mutated, &sources).is_empty(), "{to}");
    }
}

/// The stock post's one dispatch, its whitespace removed: the stock recheck
/// as the queue's recheck, and the stock intent writer in `before_dispatch`,
/// with the redemption the pass took.
const STOCK_POST_CALL: &str = ".post_approved_import(self.tally_config(),&identity,approved,recheck_stock_item_for_dispatch,|passed|{letlock=ExclusiveAdmission::acquire_or_refuse(data_dir).map_err(|refusal|{BeforeDispatchError::Refused(UnderLockRefusal::Admission(refusal))})?;record_stock_item_intent(data_dir,&lock,&batch,passed,&taken).map_err(stock_intent_refusal)},)";

/// The stock post's take: on the server's own approvals holder.
const STOCK_POST_TAKE: &str =
    "let(taken,approved,held)=self.post_approvals.take_for_dispatch(batch_id,&binding)?;";

/// The owed check, its call and its comparison.
const STOCK_OWED_CALL: &str = "owed_digest(&approved,&batch)?;";
const STOCK_OWED_BODY: &str = "ifapproved.xml_sha256()!=batch.batch_sha256(){returnErr(";

/// Problems with how the stock post dispatches (#1381): the stock intent
/// writer has one caller, the stock post's `before_dispatch`, which hands it
/// the redemption the same pass took on the server's approvals holder; the
/// stock recheck has one use, as that dispatch's recheck; and the owed check
/// that the approved bytes are the batch's runs after the take and before the
/// lease and the dispatch. Each text is read as code only, without whitespace.
/// `sources` is every non-test source, as [`other_sources`] gives them.
fn stock_post_problems(sources: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    let code: Vec<(String, String)> = (sources.iter())
        .map(|(path, text)| (path.clone(), squashed(&code_only(text))))
        .collect();
    let count = |needle: &str| -> usize {
        code.iter()
            .map(|(_, text)| text.matches(needle).count())
            .sum()
    };
    let raw = (sources.iter())
        .find(|(path, _)| is_source(path, "src/agent_master_stock_tools.rs"))
        .map_or(String::new(), |(_, text)| code_only(text));
    let tools = squashed(&raw);
    // The pass, to the brace that closes it at the impl's indent.
    let pass = raw
        .find("    async fn post_stock_item_pass(")
        .map_or("", |start| {
            let rest = &raw[start..];
            &rest[..rest.find("\n    }\n").map_or(rest.len(), |end| end + 7)]
        });
    let pass = squashed(pass);
    let at = |needle: &str| {
        (pass.matches(needle).count() == 1)
            .then(|| pass.find(needle))
            .flatten()
    };
    let order = [
        at(STOCK_POST_TAKE),
        at(STOCK_OWED_CALL),
        at("dispatch_lease::acquire("),
        at(STOCK_POST_CALL),
        at("drop(taken);"),
    ];
    let ordered =
        order.iter().all(Option::is_some) && order.windows(2).all(|pair| pair[0] < pair[1]);
    // `taken` is bound once, by the take, and used only by the writer's call
    // and the drop after the dispatch; the three posts take once each.
    if !ordered || pass.matches("taken").count() != 3 || count("take_for_dispatch(") != 3 {
        problems.push(
            "the stock post takes its approval on its own holder, checks the owed digest, \
             then dispatches with that redemption"
                .into(),
        );
    }
    let writer = "record_stock_item_intent(";
    if count(writer) - count(&format!("fn{writer}")) != 1 {
        problems.push("the stock intent writer is called once, by the stock post".into());
    }
    // Its definition, the stock post's import of it, and the dispatch.
    let recheck = "recheck_stock_item_for_dispatch";
    if count(recheck) != 3
        || count(&format!("fn{recheck}(")) != 1
        || tools
            .matches(&format!("{{{recheck},stock_company_marks}};"))
            .count()
            != 1
    {
        problems.push("the stock recheck is used once, as the stock post's recheck".into());
    }
    if tools.matches(STOCK_OWED_BODY).count() != 1 || count("owed_digest(") != 2 {
        problems.push("the owed check compares the approved digest with the batch's".into());
    }
    problems
}

#[test]
fn the_stock_post_dispatches_once_with_its_own_redemption_after_the_owed_check() {
    let sources = other_sources();
    assert_eq!(stock_post_problems(&sources), Vec::<String>::new());
    let edit = |source: &str, from: &str, to: &str| {
        let mut mutated = sources.clone();
        let entry = (mutated.iter_mut())
            .find(|(path, _)| is_source(path, source))
            .expect("the source is scanned");
        assert_eq!(
            entry.1.matches(from).count(),
            1,
            "the edit starts once: {from}"
        );
        entry.1 = entry.1.replacen(from, to, 1);
        mutated
    };
    let tools = "src/agent_master_stock_tools.rs";
    let owed = "            owed_digest(&approved, &batch)?;\n";
    let lease = "            let _endpoint_dispatch_lease";
    let dropped = "            drop(taken);\n";
    let mutations = [
        // The owed check skipped, moved after the dispatch, or made to pass.
        edit(tools, owed, ""),
        edit(tools, dropped, &format!("{dropped}{owed}")),
        edit(
            tools,
            "if approved.xml_sha256() != batch.batch_sha256() {",
            "if approved.xml_sha256() != approved.xml_sha256() {",
        ),
        // The redemption taken on a second approvals holder, or another
        // redemption handed to the writer.
        edit(
            tools,
            "self.post_approvals.take_for_dispatch(batch_id, &binding)?;",
            "PostApprovals::new(data_dir).take_for_dispatch(batch_id, &binding)?;",
        ),
        edit(
            tools,
            lease,
            &format!("            let taken = self.post_approvals.take_for_dispatch(batch_id, &binding)?.0;\n{lease}"),
        ),
        edit(tools, "&batch, passed, &taken)", "&batch, passed, &other)"),
        // The ledger recheck in place of the stock one.
        edit(
            tools,
            "                    recheck_stock_item_for_dispatch,\n",
            "                    recheck_master_for_dispatch,\n",
        ),
        // A second caller of the writer, or a second use of the recheck.
        edit(
            "src/agent_master_post.rs",
            "\n/// The digest of `prepared`'s writes",
            "\nfn again() { let _ = record_stock_item_intent(d, l, b, p, r); }\n/// The digest of `prepared`'s writes",
        ),
        edit(
            "src/agent_master_post.rs",
            "\n/// The digest of `prepared`'s writes",
            "\nfn again() { let _ = recheck_stock_item_for_dispatch; }\n/// The digest of `prepared`'s writes",
        ),
    ];
    for (at, mutated) in mutations.iter().enumerate() {
        assert_ne!(mutated, &sources, "mutation {at} changed nothing");
        assert!(!stock_post_problems(mutated).is_empty(), "mutation {at}");
    }
}

/// Whether `path` from [`other_sources`] is the crate's `source`, whatever the
/// separator.
fn is_source(path: &str, source: &str) -> bool {
    path.replace('\\', "/")
        .ends_with(&format!("src-tauri/{source}"))
}

/// Every non-test source file of the crate but the approvals holder and the
/// post path, as (path, text).
fn other_sources() -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut directories = vec![repo().join("src-tauri/src")];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(&directory).expect("src-tauri/src is readable") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let is_rust = name.ends_with(".rs");
            let is_test =
                name.ends_with("_tests.rs") || name.contains("_tests_") || name == "tests.rs";
            if is_rust && !is_test && name != "agent_import_approval.rs" {
                let text = fs::read_to_string(&path).expect("a readable source file");
                found.push((path.display().to_string(), text));
            }
        }
    }
    found
}

#[test]
fn only_the_approvals_holder_makes_the_totals_form() {
    let post = read("src-tauri/src/agent_import_post.rs");
    let approval = read("src-tauri/src/agent_import_approval.rs");
    let others = other_sources();
    assert!(
        others.len() > 50,
        "the scan reads the crate: {}",
        others.len()
    );
    assert_eq!(
        totals_form_problems(&post, &approval, &others),
        Vec::<String>::new()
    );
    // The check itself: each way of widening it is caught.
    let mut named_elsewhere = others.clone();
    named_elsewhere[0]
        .1
        .push_str("\nconst X: u8 = 0; // PreviewForm::TotalsOnly\n");
    for (broken_post, broken_approval, broken_others) in [
        (post.clone(), approval.clone(), named_elsewhere),
        (
            post.clone(),
            format!("{approval}\nconst Y: PreviewForm = PreviewForm::TotalsOnly;\n"),
            others.clone(),
        ),
        (
            post.clone(),
            format!("{approval}\nuse PreviewForm::*;\n"),
            others.clone(),
        ),
        (
            post.replace(
                "(form == PreviewForm::Listed && preview_lists_vouchers)",
                "(preview_lists_vouchers)",
            ),
            approval.clone(),
            others.clone(),
        ),
        (
            post.replace(
                "(form == PreviewForm::Listed && preview_lists_vouchers)",
                "(form == PreviewForm::Listed)",
            ),
            approval.clone(),
            others.clone(),
        ),
        (
            post.replace(
                ".then(|| self.post_approvals.note_listed_did_not_fit(batch_id)),",
                ".then(|| Box::new(|| {}) as Box<dyn FnOnce() + Send>),",
            ),
            approval.clone(),
            others.clone(),
        ),
    ] {
        assert!(!totals_form_problems(&broken_post, &broken_approval, &broken_others).is_empty());
    }
}

/// `source` with each comment, string literal and character literal replaced
/// by one space, so that a word or a parenthesis inside one is not read as
/// code. Raw and byte strings are literals too; a lifetime such as `'a` is code.
fn code_only(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let identifier = |at: usize| chars[at].is_alphanumeric() || chars[at] == '_';
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    while at < chars.len() {
        let character = chars[at];
        let next = chars.get(at + 1).copied();
        if character == '/' && next == Some('/') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
            out.push(' ');
            continue;
        }
        if character == '/' && next == Some('*') {
            let mut depth = 0_usize;
            while at < chars.len() {
                if chars[at] == '/' && chars.get(at + 1) == Some(&'*') {
                    depth += 1;
                    at += 2;
                } else if chars[at] == '*' && chars.get(at + 1) == Some(&'/') {
                    depth -= 1;
                    at += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    at += 1;
                }
            }
            out.push(' ');
            continue;
        }
        let raw_prefix = character == 'r'
            && (at == 0
                || !identifier(at - 1)
                || (chars[at - 1] == 'b' && (at == 1 || !identifier(at - 2))));
        if raw_prefix {
            let mut quote = at + 1;
            while chars.get(quote) == Some(&'#') {
                quote += 1;
            }
            if chars.get(quote) == Some(&'"') {
                let hashes = quote - at - 1;
                let mut end = quote + 1;
                while end < chars.len()
                    && !(chars[end] == '"'
                        && (1..=hashes).all(|offset| chars.get(end + offset) == Some(&'#')))
                {
                    end += 1;
                }
                at = end + 1 + hashes;
                out.push(' ');
                continue;
            }
        }
        if character == '"' {
            at += 1;
            while at < chars.len() && chars[at] != '"' {
                at += if chars[at] == '\\' { 2 } else { 1 };
            }
            at += 1;
            out.push(' ');
            continue;
        }
        if character == '\'' {
            if next == Some('\\') {
                let mut end = at + 3;
                while end < chars.len() && chars[end] != '\'' {
                    end += 1;
                }
                at = end + 1;
                out.push(' ');
                continue;
            }
            if chars.get(at + 2) == Some(&'\'') {
                at += 3;
                out.push(' ');
                continue;
            }
        }
        out.push(character);
        at += 1;
    }
    out
}

/// Whether each `MessageBoxW` call in `source` names `MB_SYSTEMMODAL` among its
/// arguments, in source order (#1780): the code from the opening parenthesis
/// to the one that closes it. Comments and literals are not code, so a flag
/// named only in a comment does not count.
fn message_box_calls_are_system_modal(source: &str) -> Vec<bool> {
    let code = code_only(source);
    let mut calls = Vec::new();
    let mut rest = code.as_str();
    while let Some(at) = rest.find("MessageBoxW(") {
        let after = &rest[at + "MessageBoxW(".len()..];
        let mut depth = 1_usize;
        let mut end = after.len();
        for (index, character) in after.char_indices() {
            match character {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = index;
                        break;
                    }
                }
                _ => {}
            }
        }
        calls.push(after[..end].contains("MB_SYSTEMMODAL"));
        rest = &after[end..];
    }
    calls
}

/// A Windows box opened without `MB_SYSTEMMODAL` is drawn behind Tally when the
/// last input went to Tally seconds before it opened (#1780, #2107). Every
/// `MessageBoxW` call of `approved_import.rs` must carry it, so a box added or
/// changed later fails here rather than in review. The six boxes are the
/// post's, the review's, the stop release's, the ledger creation's, the
/// settlement's and the row release's.
#[test]
fn every_windows_message_box_is_system_modal() {
    let calls = message_box_calls_are_system_modal(&read("src-tauri/src/tally/approved_import.rs"));
    assert!(
        calls.len() >= 7,
        "fewer MessageBoxW calls than the seven known boxes: {calls:?}"
    );
    assert!(
        calls.iter().all(|system_modal| *system_modal),
        "a MessageBoxW call lacks MB_SYSTEMMODAL: {calls:?}"
    );
    // The check must see a missing flag.
    assert_eq!(
        message_box_calls_are_system_modal(
            "MessageBoxW(null, text, title, MB_YESNOCANCEL | MB_TOPMOST)"
        ),
        [false]
    );
    assert_eq!(
        message_box_calls_are_system_modal(
            "MessageBoxW(null, text, title, MB_YESNOCANCEL | MB_SYSTEMMODAL) MessageBoxW(a, (b), c)"
        ),
        [true, false]
    );
    // A flag named only in a comment or a literal is not the flag: each of
    // the five boxes names it in a comment as well.
    assert_eq!(
        message_box_calls_are_system_modal(
            "MessageBoxW(\n    null,\n    text,\n    // MB_SYSTEMMODAL keeps it above Tally\n    MB_YESNOCANCEL | MB_TOPMOST,\n)"
        ),
        [false]
    );
    assert_eq!(
        message_box_calls_are_system_modal(
            "MessageBoxW(null, \"MB_SYSTEMMODAL\", r#\"MB_SYSTEMMODAL\"#, /* MB_SYSTEMMODAL */ MB_TOPMOST)"
        ),
        [false]
    );
    // A parenthesis inside a literal does not end the call, and a call named
    // only in a comment is not a call.
    assert_eq!(
        message_box_calls_are_system_modal("MessageBoxW(null, \")\", ')', MB_SYSTEMMODAL)"),
        [true]
    );
    assert_eq!(
        message_box_calls_are_system_modal(
            "// MessageBoxW(null, t, c, MB_TOPMOST)\nlet a: &'a str = x;"
        ),
        Vec::<bool>::new()
    );
}
