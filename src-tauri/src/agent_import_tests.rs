#![allow(
    clippy::disallowed_methods,
    reason = "test doubles: local sockets, servers and processes"
)]
use super::super::ToolResponse;
use super::*;
use bridge_tally_transport::TallyEndpointConfig;
use tally_protocol_simulator::{
    Fixture, ResponseFraming, ScenarioPlan, SequenceSimulator, WireEncoding,
};

const GUID: &str = "00000000-0000-4000-8000-000000000001";
const CAPTURED_GUID: &str = "61c6de69-1748-461c-ad3f-162cb949df9f";

fn captured_catalogue_payload() -> ImportPayload<String> {
    let mut input = payload();
    input.company_guid = CAPTURED_GUID.into();
    for voucher in &mut input.vouchers {
        voucher.voucher_type = VoucherType::Journal;
    }
    for entry in input
        .vouchers
        .iter_mut()
        .flat_map(|voucher| &mut voucher.entries)
    {
        entry.ledger = match entry.ledger.as_str() {
            "Expense" => "Bridge Nested Debtor WR4",
            "Bank" => "Cash",
            "Income" => "WR2 Sales",
            _ => unreachable!("known simulator payload ledger"),
        }
        .into();
    }
    input
}

/// The shared valid batch. Its Payment and Receipt carry no `reference`,
/// which these types refuse: the qualified bank shape has no such element.
/// `agent_import_post_tests` covers reference rendering on a Journal.
fn payload() -> ImportPayload<String> {
    serde_json::from_value(json!({"company_guid":GUID,"vouchers":[
        {"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Payment","narration":"Paid & settled","entries":[{"ledger":"Expense","amount":"12.50","side":"Dr"},{"ledger":"Bank","amount":"12.50","side":"Cr"}]},
        {"bridge_txn_id":"txn-002","date":"2026-09-02","voucher_type":"Receipt","entries":[{"ledger":"Bank","amount":"7.50","side":"Dr"},{"ledger":"Income","amount":"7.50","side":"Cr"}]}
    ]})).expect("sample payload")
}

/// [`captured_catalogue_payload`] as `validate_payload` returns it.
fn admitted_captured_payload() -> ImportPayload {
    validate_payload(captured_catalogue_payload()).expect("captured payload")
}

/// [`payload`] as `validate_payload` returns it, with its dates parsed.
fn admitted_payload() -> ImportPayload {
    validate_payload(payload()).expect("sample payload")
}

/// `validate_payload`'s verdict on a batch, without the batch it returns.
fn payload_verdict<D: PayloadDate + Clone>(payload: &ImportPayload<D>) -> Result<(), FailureCode> {
    validate_payload(payload.clone()).map(drop)
}

/// A stored date, written as the journal holds it.
fn stored_date(text: &str) -> TallyDate {
    TallyDate::parse(text).expect("a YYYYMMDD date")
}

#[tokio::test]
async fn batch_total_overflow_is_refused_before_dispatch_or_persistence() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let mut input = payload();
    for entry in input
        .vouchers
        .iter_mut()
        .flat_map(|voucher| &mut voucher.entries)
    {
        entry.amount = format!("{}.99", "9".repeat(253));
    }
    payload_verdict(&input).expect("each voucher individually fits exact decimal bounds");
    let result = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await;
    let failure = result.err().unwrap();
    assert_eq!(failure.code, "voucher_amount_overflow");
    assert!(failure.evidence.is_none());
    assert!(!directory.path().join("imports").exists());
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
}

/// A narration the agent readers would rewrite is refused by the build itself,
/// before any Tally request or file: a native post of it could never be bound.
#[tokio::test]
async fn a_narration_that_would_read_back_rewritten_is_refused_at_build() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let mut input = payload();
    input.vouchers[0].narration = Some("Paid \u{fffd}#5; settled".into());
    payload_verdict(&input).expect("a saved batch holding it is still admitted");
    let result = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await;
    let failure = result.err().unwrap();
    assert_eq!(failure.code, "voucher_text_invalid");
    assert!(failure.evidence.is_none());
    assert!(!directory.path().join("imports").exists());
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
}

/// In a batch with several defects, `build_import_xml` reports the first one
/// `validate_payload` finds, before the narration refusal that runs after it
/// (#1055). Both are refused before any read or write.
#[tokio::test]
async fn a_batch_with_several_defects_reports_the_validation_defect_before_the_narration() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let build = |input: &ImportPayload<String>| {
        let args = serde_json::to_value(input).unwrap();
        let server = &server;
        async move { server.build_import_xml(&args).await.err().expect("refused") }
    };
    // Control: the rewritten narration alone is refused as such.
    let mut narration_only = payload();
    narration_only.vouchers[0].narration = Some("Synthetic \u{fffd}#4; test only".into());
    let failure = build(&narration_only).await;
    assert_eq!(failure.code, "voucher_text_invalid");
    assert!(failure.evidence.is_none());
    // With a second voucher's ledger name empty as well, that defect wins.
    let mut both = narration_only.clone();
    both.vouchers[1].entries[0].ledger = String::new();
    assert_eq!(
        payload_verdict(&both),
        Err(ImportPayloadCode::EntryInvalid.into())
    );
    let failure = build(&both).await;
    assert_eq!(failure.code, "voucher_entry_invalid");
    assert!(failure.evidence.is_none());
    assert!(!directory.path().join("imports").exists());
}

/// `wire` as a saved batch holds it: the same vouchers with each date parsed,
/// and none of `validate_payload`'s other checks applied.
fn saved(wire: &ImportPayload<String>) -> ImportPayload {
    ImportPayload {
        company_guid: wire.company_guid.clone(),
        vouchers: wire
            .vouchers
            .iter()
            .map(|voucher| {
                let date = normalized_date(&voucher.date).expect("a valid sample date");
                let entries = voucher.parsed_entries().expect("a sample amount");
                voucher.admitted(date, entries)
            })
            .collect(),
        amends_batch_id: wire.amends_batch_id.clone(),
    }
}

/// A tool's date is parsed where `validate_payload` checks it: in each form
/// `normalized_date` accepts, to the date the journal stores, and refused by
/// the same code, at the same point among the other refusals (#1307).
#[test]
fn a_tool_date_is_parsed_where_validate_payload_checks_it() {
    for text in ["2026-09-01", "20260901", "2026-0901"] {
        let mut input = payload();
        input.vouchers[0].date = text.into();
        let admitted = validate_payload(input).expect(text);
        assert_eq!(admitted.vouchers[0].date, stored_date("20260901"), "{text}");
        assert_eq!(admitted.vouchers[1].date, stored_date("20260902"), "{text}");
    }
    for text in ["20260431", "2026-02-29", "", "2026/09/01", "26-09-01"] {
        let mut input = payload();
        input.vouchers[0].date = text.into();
        assert_eq!(
            payload_verdict(&input),
            Err(ReadCode::InvalidDate.into()),
            "{text}"
        );
    }
    // An earlier voucher's later check still wins over a later voucher's date.
    let mut input = payload();
    input.vouchers[0].entries.truncate(1);
    input.vouchers[1].date = "20260431".into();
    assert_eq!(
        payload_verdict(&input),
        Err(ImportPayloadCode::EntriesTooFew.into())
    );
    // Within one voucher, the transaction id is checked before the date...
    let mut input = payload();
    input.vouchers[0].bridge_txn_id = String::new();
    input.vouchers[0].date = "20260431".into();
    assert_eq!(
        payload_verdict(&input),
        Err(ImportPayloadCode::TxnIdInvalidOrDuplicate.into())
    );
    // ...and the date before the entries.
    let mut input = payload();
    input.vouchers[0].date = "20260431".into();
    input.vouchers[0].entries.truncate(1);
    assert_eq!(payload_verdict(&input), Err(ReadCode::InvalidDate.into()));
}

/// The saved-batch check (`admit_saved_voucher_integrity`) runs
/// `validate_payload` on a stored batch, whose dates are already parsed. Every
/// refusal it can give that is not about a date is the one the same batch gets
/// from the tool (#1307).
#[test]
fn a_saved_batch_gets_every_non_date_refusal_a_tool_payload_gets() {
    type Edit = fn(&mut ImportPayload<String>);
    let cases: [(FailureCode, Edit); 17] = [
        (ImportPayloadCode::ShapesMixed.into(), |input| {
            input.vouchers[1].voucher_type = VoucherType::Journal;
        }),
        (ImportPayloadCode::CountInvalid.into(), |input| {
            input.company_guid = " ".into()
        }),
        (ImportPayloadCode::CountInvalid.into(), |input| {
            input.vouchers.clear()
        }),
        (ImportPayloadCode::CountInvalid.into(), |input| {
            input.vouchers = vec![input.vouchers[0].clone(); MAX_VOUCHERS + 1];
        }),
        (ImportPayloadCode::TxnIdInvalidOrDuplicate.into(), |input| {
            input.vouchers[1].bridge_txn_id = input.vouchers[0].bridge_txn_id.clone();
        }),
        (ImportPayloadCode::EntriesTooFew.into(), |input| {
            input.vouchers[0].entries.truncate(1);
        }),
        (ImportPayloadCode::NarrationReservedMarker.into(), |input| {
            input.vouchers[0].narration = Some("[BRIDGE:forged]".into());
        }),
        (ImportPayloadCode::TextInvalid.into(), |input| {
            input.vouchers[0].narration = Some(String::new());
        }),
        (ImportPayloadCode::TextInvalid.into(), |input| {
            input.vouchers[0].voucher_number = Some("PV\u{1}".into());
        }),
        (ImportPayloadCode::NumberInvalid.into(), |input| {
            input.vouchers[0].voucher_number = Some("PV$1".into());
        }),
        (ImportPayloadCode::EntryInvalid.into(), |input| {
            input.vouchers[0].entries[0].ledger = String::new();
        }),
        (
            ImportPayloadCode::UniqueLedgerLimitExceeded.into(),
            |input| {
                let entry = input.vouchers[0].entries[0].clone();
                input.vouchers[0].entries = (0..=MAX_MASTER_NAMES)
                    .map(|index| ImportEntry {
                        ledger: format!("Ledger {index}"),
                        ..entry.clone()
                    })
                    .collect();
            },
        ),
        (ImportPayloadCode::NotBalanced.into(), |input| {
            input.vouchers[0].entries[0].amount = "13.50".into();
        }),
        (ImportPostCode::VoucherAmountOverflow.into(), |input| {
            let huge = format!("{}.99", "9".repeat(253));
            let entry = input.vouchers[0].entries[0].clone();
            input.vouchers[0].entries.push(ImportEntry {
                ledger: "Other Expense".into(),
                ..entry
            });
            for entry in &mut input.vouchers[0].entries {
                entry.amount = huge.clone();
            }
        }),
        (ImportPayloadCode::EntryLedgerRepeated.into(), |input| {
            input.vouchers[0].entries[1].ledger = input.vouchers[0].entries[0].ledger.clone();
        }),
        (
            ImportPayloadCode::NumberUnqualifiedForType.into(),
            |input| {
                input.vouchers[0].voucher_number = Some("PV-1".into());
            },
        ),
        (
            ImportPayloadCode::ReferenceUnqualifiedForType.into(),
            |input| {
                input.vouchers[0].reference = Some("REF-1".into());
            },
        ),
    ];
    for (code, edit) in cases {
        let mut wire = payload();
        edit(&mut wire);
        assert_eq!(payload_verdict(&wire), Err(code), "tool: {}", code.as_str());
        assert_eq!(
            payload_verdict(&saved(&wire)),
            Err(code),
            "saved: {}",
            code.as_str()
        );
    }
    assert_eq!(payload_verdict(&saved(&payload())), Ok(()));
}

/// The hand-import file of the shared sample batch, pinned by the sha256 the
/// same render had on master `9fd63a85`, before the voucher date was typed
/// (#1307). Its vouchers are bank vouchers, so each carries `EFFECTIVEDATE`
/// beside `DATE`; the batch sent with `YYYYMMDD` dates renders the same file.
#[test]
fn the_hand_import_file_of_the_sample_batch_is_pinned_byte_for_byte() {
    let xml = render_import_xml(
        &crate::synthetic_company_name("Synthetic Accounts"),
        &admitted_payload().vouchers,
        "bridge-batch-pin",
    );
    assert_eq!(
        sha256_hex(xml.as_bytes()),
        "d4499fd24c7814de5ce922907670417390907b8ef9d19b32552afd32920b434c"
    );
    for date in ["20260901", "20260902"] {
        assert_eq!(xml.matches(&format!("<DATE>{date}</DATE>")).count(), 1);
        assert_eq!(
            xml.matches(&format!("<EFFECTIVEDATE>{date}</EFFECTIVEDATE>"))
                .count(),
            1
        );
    }
    assert_eq!(xml.matches("<DATE>").count(), 2);
    assert_eq!(xml.matches("<EFFECTIVEDATE>").count(), 2);
    let mut compact = payload();
    for voucher in &mut compact.vouchers {
        voucher.date = voucher.date.replace('-', "");
    }
    let compact = validate_payload(compact).unwrap();
    assert_eq!(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &compact.vouchers,
            "bridge-batch-pin"
        ),
        xml
    );
}

#[test]
fn narration_and_reference_reject_reserved_markers_after_entity_decoding() {
    for text in ["[bridge:forged]", "&#91;BrIdGe:forged]"] {
        let mut input = payload();
        input.vouchers[0].narration = Some(text.to_string());
        assert_eq!(
            payload_verdict(&input),
            Err(ImportPayloadCode::NarrationReservedMarker.into())
        );

        let mut input = payload();
        input.vouchers[0].reference = Some(text.to_string());
        assert_eq!(
            payload_verdict(&input),
            Err(ImportPayloadCode::NarrationReservedMarker.into())
        );
    }
}

#[test]
fn import_ledger_append_rolls_back_a_partial_failing_write() {
    struct FailingWriter {
        bytes: Vec<u8>,
    }

    impl ImportLedgerWriter for FailingWriter {
        fn length(&mut self) -> std::io::Result<u64> {
            Ok(self.bytes.len() as u64)
        }

        fn append(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.bytes.extend_from_slice(&bytes[..1]);
            Err(std::io::Error::other("synthetic write failure"))
        }

        fn sync(&mut self) -> std::io::Result<()> {
            Ok(())
        }

        fn sync_entry(&mut self) -> std::io::Result<()> {
            Ok(())
        }

        fn truncate(&mut self, length: u64) -> std::io::Result<()> {
            self.bytes.truncate(length as usize);
            Ok(())
        }
    }

    let mut writer = FailingWriter {
        bytes: b"before\n".to_vec(),
    };
    assert_eq!(
        append_import_ledger_bytes(&mut writer, b"after\n"),
        Err(ImportLedgerCode::Unavailable.into())
    );
    assert_eq!(writer.bytes, b"before\n");
}

#[test]
fn external_import_ledger_read_refuses_busy_admission_without_waiting() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let settings = super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    };
    let server = Server::new(settings.clone());
    let append_admission = server
        .lock_import_admission()
        .expect("append admission lock");
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        started_tx.send(()).expect("reader started");
        done_tx
            .send(Server::new(settings).import_ledger())
            .expect("reader completed");
    });
    started_rx.recv().expect("reader started");
    let result = done_rx.recv_timeout(std::time::Duration::from_secs(2));
    drop(append_admission); // Release even if the assertion fails, so no reader is stranded.
    assert_eq!(
        result.expect("reader must not wait for the lock").err(),
        Some(ImportFileCode::AdmissionBusy.into())
    );
    assert!(server.import_ledger().unwrap().is_empty());
    reader.join().expect("reader thread");
}

#[test]
fn concurrent_verifications_publish_one_proof_and_status_under_one_admission() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let settings = super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    };
    let server = Server::new(settings.clone());
    let initial = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-proof".into(),
        company_guid: GUID.into(),
        company: None,
        txn_ids: vec![],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".into(),
        built_at: now(),
        status: "built".into(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".into(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![],
    };
    server.append_import_ledger(&initial).unwrap();
    let generation = server
        .latest_import_snapshot(&initial.batch_id)
        .unwrap()
        .unwrap()
        .generation;
    let admission = server
        .lock_import_admission()
        .expect("hold publication admission");
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let verdicts = [
        VerificationStatus::PostedVerified,
        VerificationStatus::VerificationIncomplete,
    ];
    let writers = verdicts.map(|verdict| {
        let line = initial.clone();
        let settings = settings.clone();
        let started = started_tx.clone();
        let done = done_tx.clone();
        std::thread::spawn(move || {
            let state = verdict.as_str();
            let proof = json!({"batch_id":"batch-proof", "company":{"name":state}, "writer":state});
            started.send(()).expect("writer started");
            let result = Server::new(settings)
                .persist_import_verification(&proof, &line, verdict, generation);
            done.send(result).expect("writer result");
        })
    });
    for _ in 0..2 {
        started_rx.recv().expect("both writers started");
    }
    let results: Vec<_> = (0..2)
        .map(|_| done_rx.recv_timeout(std::time::Duration::from_secs(2)))
        .collect();
    // Neither busy writer saved a proof.
    assert!(
        !directory.path().join("imports").exists()
            || fs::read_dir(directory.path().join("imports"))
                .unwrap()
                .all(|entry| !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains(".proof."))
    );
    drop(admission);
    for writer in writers {
        writer.join().expect("publication writer");
    }
    for result in results {
        assert_eq!(
            result.expect("busy writer must return"),
            Err(ImportFileCode::AdmissionBusy.into())
        );
    }
    for (index, verdict) in verdicts.into_iter().enumerate() {
        let state = verdict.as_str();
        let proof = json!({"batch_id":"batch-proof", "company":{"name":state}, "writer":state});
        let result = server.persist_import_verification(&proof, &initial, verdict, generation);
        if index == 0 {
            result.unwrap();
        } else {
            assert_eq!(result, Err(ImportVerifyCode::ConflictRetry.into()));
        }
    }
    let [json_path, md_path] = server.current_proof_paths("batch-proof");
    let proof: Value =
        serde_json::from_slice(&fs::read(json_path).expect("JSON proof")).expect("parseable proof");
    let markdown = fs::read_to_string(md_path).expect("Markdown proof");
    let latest = server
        .latest_import_snapshot("batch-proof")
        .expect("ledger read")
        .expect("published status");
    assert_eq!(proof["writer"], latest.batch.status);
    assert!(markdown.contains(&format!("- Company: `{}`", latest.batch.status)));
    // The files carry the status the ledger records, not the caller's copy.
    assert_eq!(proof["verification_status"], latest.batch.status);
    assert!(markdown.contains(&format!("- Verification status: `{}`", latest.batch.status)));
}

/// A batch whose latest verification an older build recorded reads that
/// build's single proof file; a later verification's proof is current beside
/// it, and the older file is never touched (#911).
#[test]
fn the_journal_decides_between_an_older_builds_proof_and_a_saved_one() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-legacy".into(),
        company_guid: GUID.into(),
        company: None,
        txn_ids: vec![],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".into(),
        built_at: now(),
        status: "posted_verified".into(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".into(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![],
    };
    server.append_import_ledger(&line).unwrap();
    let older = |server: &Server| {
        let _admission = server.lock_import_admission().unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::from(&line))
            .unwrap();
    };
    older(&server);
    let imports = server.imports_dir().unwrap();
    fs::create_dir_all(&imports).unwrap();
    let legacy = imports.join("batch-legacy.proof.json");
    fs::write(&legacy, b"older proof").unwrap();
    assert_eq!(
        server.read_persisted_proof("batch-legacy").unwrap(),
        b"older proof"
    );
    server.save_current_proof("batch-legacy", b"newer proof");
    assert_eq!(
        server.read_persisted_proof("batch-legacy").unwrap(),
        b"newer proof"
    );
    assert_eq!(fs::read(&legacy).unwrap(), b"older proof");
    // An older build verifies again: its file is current once more.
    older(&server);
    assert_eq!(
        server.read_persisted_proof("batch-legacy").unwrap(),
        b"older proof"
    );
}

#[test]
fn schema_balance_matcher_rendering_and_ledger_append_are_fail_closed() {
    let input = admitted_payload();
    payload_verdict(&input).expect("valid payload");
    let mut unbalanced = input.clone();
    unbalanced.vouchers[0].entries[1].amount = ImportAmount::parse("12.49").unwrap();
    assert_eq!(
        payload_verdict(&unbalanced),
        Err(ImportPayloadCode::NotBalanced.into())
    );
    // The generic agent catalogue carries no scope-qualified fold authority.
    // It may offer the observed spelling, but only byte equality is `exact`.
    for wanted in ["bank ", "bank", "BANK"] {
        let matched = one_master_match(wanted, &["Bank"]);
        assert_eq!(matched["match_state"], "near_miss");
        assert_eq!(matched["reason"], "master_binding_near_miss");
        assert!(matched.get("exact_live_spelling").is_none());
        assert_eq!(
            matched["candidates"][0]["name"][super::super::PARTY_NAME_MARKER],
            "Bank"
        );
    }
    // A non-breaking space, an en dash and a curly quote are **not** on that
    // list. Each still reaches its master through the wide fold, so the caller
    // sees one candidate and confirms it; what it no longer gets is an answer
    // and a live spelling to copy into the exact-only write gate.
    for (wanted, live) in [
        ("A\u{a0}B", "A B"),
        ("Fees-Admin", "Fees\u{2013}Admin"),
        ("Bob's", "Bob\u{2019}s"),
    ] {
        let matched = one_master_match(wanted, &[live]);
        assert_eq!(
            matched["match_state"], "near_miss",
            "{wanted} resolved on an unverified fold"
        );
        assert!(matched.get("exact_live_spelling").is_none());
        assert_eq!(
            matched["candidates"][0]["name"][super::super::PARTY_NAME_MARKER],
            live
        );
    }
    assert_eq!(one_master_match("Bank", &["Bank"])["match_state"], "exact");
    // A shorter name that a live ledger extends is a near-miss with one
    // candidate, and one candidate is still not a decision.
    let near = one_master_match("Bank", &["Bank Charges"]);
    assert_eq!(near["match_state"], "near_miss");
    assert_eq!(near["reason"], "master_binding_near_miss");
    assert!(near.get("exact_live_spelling").is_none());
    assert_eq!(
        near["candidates"][0]["name"][super::super::PARTY_NAME_MARKER],
        "Bank Charges"
    );
    let xml = render_import_xml(
        &crate::synthetic_company_name("Book & Co"),
        &input.vouchers,
        "batch-render",
    );
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains(&format!(
        "<NARRATION>Paid &amp; settled [BRIDGE:{}]</NARRATION>",
        import_identity("batch-render", "txn-001")
    )));
    assert!(xml.contains(&format!(
        "<NARRATION>[BRIDGE:{}]</NARRATION>",
        import_identity("batch-render", "txn-002")
    )));
    assert_eq!(
        voucher_input_schema()["properties"]["vouchers"]["items"]["properties"]["entries"]["items"]
            ["properties"]["side"]["enum"],
        json!(["Dr", "Cr"])
    );
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-a".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "latest_voucher_alterid_seen".to_string(),
            value: Some(4),
            master_value: Some(4),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    server.append_import_ledger(&line).expect("append");
    assert_eq!(server.import_ledger().expect("read").len(), 1);

    let settings = server.settings.clone();
    let first_settings = settings.clone();
    let first_line = line.clone();
    let second_settings = settings;
    let second_line = line.clone();
    let first =
        std::thread::spawn(move || Server::new(first_settings).append_import_ledger(&first_line));
    let second =
        std::thread::spawn(move || Server::new(second_settings).append_import_ledger(&second_line));
    let results = [
        first.join().expect("first writer"),
        second.join().expect("second writer"),
    ];
    let accepted = results.iter().filter(|result| result.is_ok()).count();
    assert!(accepted >= 1);
    for result in results.into_iter().filter_map(Result::err) {
        assert_eq!(result, FailureCode::from(ImportFileCode::AdmissionBusy));
    }
    let lines = server.import_ledger().expect("parseable ledger lines");
    assert_eq!(lines.len(), 1 + accepted);
}

#[test]
fn duplicate_detection_uses_stable_voucher_identity_independently_of_remote_id() {
    for use_guid in [true, false] {
        for remote_id in [None, Some("shared-remote")] {
            let row = |id: &str| ReadVoucher {
                remote_id: remote_id.map(str::to_string),
                guid: use_guid.then(|| id.to_string()),
                master_id: (!use_guid).then(|| id.to_string()),
                alter_id: Some(11),
                date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
                voucher_type: Some("Payment".into()),
                narration: None,
                voucher_number: None,
                cancelled: Some(false),
                optional: Some(false),
                effective_date: None,
                entries: vec![ReadEntry {
                    ledger: "Expense".into(),
                    amount: "-12.50".into(),
                    is_deemed_positive: "Yes".into(),
                }],
            };
            let first = row("1");
            let second = row("2");
            let found =
                test_duplicates(&[first.clone(), second.clone()]).expect("identified vouchers");
            assert!(found
                .iter()
                .any(|item| item["kind"] == "accounting_fingerprint"));
            assert_eq!(
                found.iter().any(|item| item["kind"] == "remote_id"),
                remote_id.is_some()
            );
            assert!(
                test_duplicates(&[first.clone(), first])
                    .expect("same identity")
                    .is_empty(),
                "repeated wire rows do not establish separate posted vouchers"
            );
            let mut different = second;
            different.entries[0].amount = "-13.00".into();
            let found = test_duplicates(&[row("1"), different]).expect("different contents");
            assert!(!found
                .iter()
                .any(|item| item["kind"] == "accounting_fingerprint"));
            assert_eq!(
                found.iter().any(|item| item["kind"] == "remote_id"),
                remote_id.is_some()
            );
        }
    }
}

#[test]
fn verification_masks_entry_diffs_and_duplicate_fingerprints_before_release() {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "synthetic-redaction-batch".into(),
        company_guid: GUID.into(),
        company: None,
        txn_ids: vec!["txn-001".into()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "synthetic-hash".into(),
        built_at: now(),
        status: "built".into(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".into(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let voucher = ReadVoucher {
        remote_id: None,
        guid: Some("synthetic-guid-1".into()),
        master_id: None,
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".into()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".into()),
        voucher_number: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![ReadEntry {
            ledger: "Private Synthetic Party".into(),
            amount: "-12.50".into(),
            is_deemed_positive: "Yes".into(),
        }],
    };
    let mut duplicate = voucher.clone();
    duplicate.guid = Some("synthetic-guid-2".into());
    duplicate.narration = None;
    let mut unrelated = duplicate.clone();
    unrelated.guid = Some("synthetic-guid-3".into());
    unrelated.entries[0].ledger = "Unrelated Synthetic Party".into();
    let mut unrelated_duplicate = unrelated.clone();
    unrelated_duplicate.guid = Some("synthetic-guid-4".into());
    let result =
        verify_observed_batch(&line, &[voucher, duplicate, unrelated, unrelated_duplicate])
            .unwrap();
    assert_eq!(result["counts"]["posted_divergent"], 1);
    assert_eq!(result["duplicates"].as_array().unwrap().len(), 1);
    assert_eq!(
        result["unrelated_duplicates_in_window"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let masked = super::super::redact_value(result.clone(), super::super::Redaction::MaskParties);
    for name in [
        "Expense",
        "Bank",
        "Private Synthetic Party",
        "Unrelated Synthetic Party",
    ] {
        assert!(
            !masked.to_string().contains(name),
            "unmasked ledger in verification output: {name}"
        );
    }
    let clear = super::super::redact_value(result, super::super::Redaction::None);
    assert_eq!(
        clear["vouchers"][0]["diffs"][0]["entries"]["observed"][0]["ledger"],
        "Private Synthetic Party"
    );
    for key in ["duplicates", "unrelated_duplicates_in_window"] {
        assert!(masked[key][0].get("fingerprint").is_none());
        assert_eq!(
            masked[key][0]["fingerprint_sha256"].as_str().unwrap().len(),
            64
        );
    }
}

#[test]
fn verification_reports_absence_divergence_and_duplicate_fingerprints() {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-b".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: input
            .vouchers
            .iter()
            .map(|voucher| voucher.bridge_txn_id.clone())
            .collect(),
        date_from: stored_date("20260901"),
        date_to: stored_date("20260902"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "latest_voucher_alterid_seen".to_string(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: input.vouchers,
    };
    let observed = vec![
        ReadVoucher {
            remote_id: Some("txn-001".to_string()),
            guid: Some("g-1".to_string()),
            alter_id: Some(12),
            date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
            voucher_type: Some("Payment".to_string()),
            narration: Some("[BRIDGE:txn-001]".to_string()),
            voucher_number: None,
            master_id: None,
            cancelled: Some(false),
            optional: Some(false),
            effective_date: None,
            entries: vec![
                ReadEntry {
                    ledger: "Expense".to_string(),
                    amount: "-12.51".to_string(),
                    is_deemed_positive: "Yes".to_string(),
                },
                ReadEntry {
                    ledger: "Bank".to_string(),
                    amount: "12.50".to_string(),
                    is_deemed_positive: "No".to_string(),
                },
            ],
        },
        ReadVoucher {
            remote_id: Some("other-id".to_string()),
            guid: Some("g-2".to_string()),
            alter_id: Some(13),
            date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
            voucher_type: Some("Payment".to_string()),
            narration: None,
            voucher_number: None,
            master_id: None,
            cancelled: Some(false),
            optional: Some(false),
            effective_date: None,
            entries: vec![
                ReadEntry {
                    ledger: "Expense".to_string(),
                    amount: "-12.51".to_string(),
                    is_deemed_positive: "Yes".to_string(),
                },
                ReadEntry {
                    ledger: "Bank".to_string(),
                    amount: "12.50".to_string(),
                    is_deemed_positive: "No".to_string(),
                },
            ],
        },
    ];
    let result = verify_observed_batch(&line, &observed).expect("verification result");
    assert_eq!(result["counts"]["posted_divergent"], 1);
    assert_eq!(result["counts"]["not_found"], 1);
    assert_eq!(result["duplicates"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        parse_import_vouchers("", CAPTURED_GUID),
        Err(ImportVerificationCode::ProtocolInvalid.into())
    );
    assert_eq!(
        parse_import_vouchers("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><RESPONSE>error</RESPONSE></BODY></ENVELOPE>", CAPTURED_GUID),
        Err(ImportVerificationCode::ProtocolInvalid.into())
    );
}

#[test]
fn verification_window_corroboration_rejects_each_unsafe_branch() {
    let voucher = |guid: &str, alter_id, date: &str| ReadVoucher {
        remote_id: None,
        guid: Some(guid.to_string()),
        alter_id: Some(alter_id),
        date: bridge_tally_core::TallyDate::parse(date).unwrap(),
        voucher_type: None,
        narration: None,
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![],
    };
    let inside = voucher("guid-1", 3, "20260901");
    assert_eq!(
        corroborate_observed_window(
            &[voucher("guid-1", 3, "20260903")],
            std::slice::from_ref(&inside),
            "20260901",
            "20260902",
        ),
        Err("window_not_honoured".to_string())
    );
    assert_eq!(
        corroborate_observed_window(
            std::slice::from_ref(&inside),
            &[voucher("guid-2", 3, "20260901")],
            "20260901",
            "20260902",
        ),
        Err("verification_incomplete:window_not_corroborated".to_string())
    );
    assert_eq!(
        corroborate_observed_window(
            std::slice::from_ref(&inside),
            std::slice::from_ref(&inside),
            "20260901",
            "20260902",
        ),
        Ok(())
    );
}

#[test]
fn verification_narration_with_truncated_text_is_not_a_completeness_marker() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>guid-1</GUID><ALTERID>3</ALTERID><NARRATION>truncated payment</NARRATION></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let observed = parse_import_vouchers(xml, "guid").expect("verification response");
    assert_eq!(
        corroborate_verification_window(&observed, &observed, "20260901", "20260902"),
        Ok(())
    );
}

#[test]
fn batch_guid_is_canonicalized_and_compared_case_insensitively() {
    let stored = canonical_batch_guid("A1B2-C3D4");
    assert_eq!(stored, "a1b2-c3d4");
    assert!(batch_guid_matches(&stored, "A1B2-C3D4"));
}

#[test]
fn unwritable_ledger_path_removes_the_written_import_file() {
    let directory = tempfile::tempdir().expect("temporary directory");
    fs::create_dir(directory.path().join("agent-import-ledger.jsonl"))
        .expect("directory makes the ledger path unwritable");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-unwritable".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(7),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let imports = server.imports_dir().unwrap();
    let _admission = server.lock_import_admission().unwrap();
    let result = persistence::persist_build(&imports, &line, b"xml", || {
        server.append_import_ledger_while_admitted(&line)
    });
    assert_eq!(result, Err(ImportLedgerCode::Unavailable.into()));
    assert!(!imports.join("batch-unwritable.xml").exists());
    assert_eq!(persistence::require_settled(&imports), Ok(()));
}

#[test]
fn unrelated_window_duplicates_do_not_block_a_verified_batch() {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-unrelated".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(7),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let expected = &line.vouchers[0];
    let posted = ReadVoucher {
        remote_id: Some("posted-1".to_string()),
        guid: Some("posted-guid".to_string()),
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".to_string()),
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    assert_eq!(expected.bridge_txn_id, "txn-001");
    let unrelated = |guid: &str| ReadVoucher {
        remote_id: Some("unrelated-duplicate".to_string()),
        guid: Some(guid.to_string()),
        alter_id: Some(3),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Journal".to_string()),
        narration: None,
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![ReadEntry {
            ledger: "Unrelated".to_string(),
            amount: "1.00".to_string(),
            is_deemed_positive: "No".to_string(),
        }],
    };
    let result = verify_observed_batch(&line, &[posted, unrelated("u-1"), unrelated("u-2")])
        .expect("verification result");
    assert_eq!(result["counts"]["posted_verified"], 1);
    assert!(result["duplicates"].as_array().is_some_and(Vec::is_empty));
    assert_eq!(
        result["unrelated_duplicates_in_window"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    assert_eq!(
        verification_status(&result, line.vouchers.len()),
        "posted_verified"
    );
}

/// The Markdown proof carries `verification_status`, lists the batch's own
/// duplicates, and shows the reconciliation banner whenever the status is not
/// `posted_verified`, including when it is absent (bridge#804).
#[test]
fn the_markdown_proof_follows_the_verification_status() {
    let banner = "this report does not confirm posting";
    let resend = "do not rebuild or resend it";
    let proof = |status: Option<&str>, duplicates: Value| {
        let mut proof = json!({"batch_id":"batch-md","counts":{"posted_verified":1},
            "vouchers":[{"bridge_txn_id":"txn-001","status":"posted_verified"}],
            "duplicates":duplicates,"unrelated_duplicates_in_window":[]});
        if let Some(status) = status {
            proof["verification_status"] = json!(status);
        }
        proof
    };
    let clean = render_proof_markdown(&proof(Some("posted_verified"), json!([])));
    assert!(!clean.contains(banner), "{clean}");
    assert!(
        clean.contains("- Verification status: `posted_verified`"),
        "{clean}"
    );
    assert!(clean.contains("- Duplicates in this batch: 0"), "{clean}");
    assert!(!clean.contains("| Duplicate in this batch |"), "{clean}");
    // #2152: the saved proof's note that no dispatch is on record is shown, and
    // it is a line, not a banner.
    assert!(!clean.contains("Dispatch record"), "{clean}");
    let mut unsent = proof(Some("posted_verified"), json!([]));
    verification::mark_found_not_sent(&mut unsent);
    let unsent = render_proof_markdown(&unsent);
    assert!(
        unsent.contains("- Dispatch record: none on this computer — found in the book, not sent by ComplyEaze Bridge\n"),
        "{unsent}"
    );
    assert!(!unsent.contains(banner), "{unsent}");
    // Not verified with no duplicates, or no status at all, is not clean either:
    // the banner follows the status, not the duplicate list. With no dispatch
    // record Bridge did not send the batch, so the banner forbids no resend.
    for status in [Some("verification_incomplete"), None] {
        let markdown = render_proof_markdown(&proof(status, json!([])));
        assert!(markdown.contains(banner), "{status:?}: {markdown}");
        assert!(markdown.contains("**Not verified"), "{markdown}");
        assert!(!markdown.contains(resend), "{markdown}");
        assert!(
            !markdown.contains("| Duplicate in this batch |"),
            "{markdown}"
        );
    }
    // A dispatch record reading verified does not override the status, and a
    // dispatched batch keeps the instruction not to resend.
    let mut dispatched = proof(Some("verification_incomplete"), json!([]));
    dispatched["dispatch"] = json!({"state":"posted_verified","response_state":"response_clean"});
    let markdown = render_proof_markdown(&dispatched);
    assert!(markdown.contains(resend), "{markdown}");
    // An error, or an unverified dispatch, shows the banner on its own, even
    // beside a verified status. Only a dispatched batch is told not to resend:
    // the wording follows the dispatch record, not the error.
    let mut errored = proof(Some("posted_verified"), json!([]));
    errored["error"] = json!({"code":"import_reconciliation_required"});
    let markdown = render_proof_markdown(&errored);
    assert!(markdown.contains(banner), "{markdown}");
    assert!(!markdown.contains(resend), "{markdown}");
    let mut unreconciled = proof(Some("posted_verified"), json!([]));
    unreconciled["dispatch"] =
        json!({"state":"reconciliation_required","response_state":"response_missing"});
    let mut errored_after_dispatch = errored.clone();
    errored_after_dispatch["dispatch"] =
        json!({"state":"posted_verified","response_state":"response_clean"});
    for flagged in [unreconciled, errored_after_dispatch] {
        let markdown = render_proof_markdown(&flagged);
        assert!(markdown.contains(resend), "{markdown}");
    }
    let duplicates = json!([
        {"kind":"remote_id","remote_id":"remote-1","count":2},
        {"kind":"accounting_fingerprint","fingerprint_sha256":"ab12","voucher_ids":["guid:a","guid:b","guid:c"],"remote_ids":[]}
    ]);
    for status in [Some("verification_incomplete"), None] {
        let markdown = render_proof_markdown(&proof(status, duplicates.clone()));
        assert!(markdown.contains(banner), "{status:?}: {markdown}");
        assert!(
            markdown.contains(&format!(
                "- Verification status: `{}`",
                status.unwrap_or("unknown")
            )),
            "{status:?}: {markdown}"
        );
        assert!(
            markdown.contains("- Duplicates in this batch: 2"),
            "{markdown}"
        );
        assert!(
            markdown.contains("| remote_id | `remote-1` | 2 |"),
            "{markdown}"
        );
        assert!(
            markdown.contains("| accounting_fingerprint | `ab12` | 3 |"),
            "{markdown}"
        );
    }
    // A REMOTEID holding a pipe or backticks keeps its row and its code span.
    let odd = json!([{"kind":"remote_id","remote_id":"a|b`c``d","count":2}]);
    let markdown = render_proof_markdown(&proof(Some("verification_incomplete"), odd));
    assert!(
        markdown.contains("| remote_id | ``` a\\|b`c``d ``` | 2 |"),
        "{markdown}"
    );
    // A line break or a space at each end keeps the row and the text whole.
    let odd = json!([{"kind":"remote_id","remote_id":"x\ny","count":2},
        {"kind":"remote_id","remote_id":" z ","count":2}]);
    let markdown = render_proof_markdown(&proof(Some("verification_incomplete"), odd));
    assert!(markdown.contains("| remote_id | `x y` | 2 |"), "{markdown}");
    assert!(
        markdown.contains("| remote_id | `  z  ` | 2 |"),
        "{markdown}"
    );
}

/// The company name comes from Tally and is printed as a code span outside any
/// table: a backtick run gets a longer fence, a pipe is left as it is, and a
/// line break becomes a space, so the line stays whole (bridge#807).
#[test]
fn the_markdown_proof_fences_the_company_name() {
    for (company, line) in [
        (json!({"name":"Plain Co"}), "\n- Company: `Plain Co`\n"),
        (
            json!({"name":"A`B``C | D"}),
            "\n- Company: ``` A`B``C | D ```\n",
        ),
        (json!({"name":"Two\nLines"}), "\n- Company: `Two Lines`\n"),
        (json!({"name":""}), "\n- Company: `  `\n"),
        (json!({"name":" \u{a0} "}), "\n- Company: `  \u{a0}  `\n"),
        (json!({}), "\n- Company: `unknown`\n"),
    ] {
        let markdown =
            render_proof_markdown(&json!({"batch_id":"batch-md","company":company.clone()}));
        assert!(markdown.contains(line), "{company}: {markdown}");
    }
}

/// Why leaving cancelled rows out of the fingerprint check (bridge#767) changes
/// no verdict. A cancelled pair could only reach `duplicates` through a batch
/// row with no entries, and a batch row is the one holder of its marker. So a
/// cancelled copy A′ carrying verified A's marker, beside an unrelated cancel C
/// of the same date and type, is refused before any duplicate check, with or
/// without C. If that admission rule ever loosens, this fails and the verdict
/// question must be asked again. A cancelled copy that kept its entries is not
/// left out, so it still blocks the batch as it did before.
#[test]
fn a_cancelled_copy_of_a_batch_marker_is_refused_before_the_duplicate_check() {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-cancelled-copy".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(7),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let posted = ReadVoucher {
        remote_id: Some("posted-1".to_string()),
        guid: Some("posted-guid".to_string()),
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".to_string()),
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    let cancel = |guid: &str, alter_id: u64, narration: Option<&str>| ReadVoucher {
        remote_id: Some(format!("{guid}-remote")),
        guid: Some(guid.to_string()),
        alter_id: Some(alter_id),
        narration: narration.map(str::to_string),
        cancelled: Some(true),
        entries: Vec::new(),
        ..posted.clone()
    };
    let copy = cancel("copy-guid", 5, Some("Paid & settled [BRIDGE:txn-001]"));
    let unrelated = cancel("unrelated-guid", 3, None);
    for observed in [
        vec![posted.clone(), copy.clone(), unrelated.clone()],
        vec![posted.clone(), copy],
    ] {
        assert_eq!(
            verify_observed_batch(&line, &observed),
            Err(ImportVerifyCode::TagAmbiguous.into())
        );
    }
    // With the marker only on A, the unrelated cancel does not touch the verdict.
    let result =
        verify_observed_batch(&line, &[posted.clone(), unrelated]).expect("verification result");
    assert_eq!(result["duplicates"], json!([]), "{result}");
    assert_eq!(
        verification_status(&result, line.vouchers.len()),
        "posted_verified"
    );
    // An unmarked cancelled copy that came back WITH A's entries still pairs
    // with A: dropped entries are measured for Journals only, and a cancel that
    // keeps them is not left out, so this verdict is what it was before #767.
    let mut kept = cancel("kept-guid", 5, None);
    kept.entries = posted.entries.clone();
    let result = verify_observed_batch(&line, &[posted, kept]).expect("verification result");
    let duplicates = result["duplicates"].as_array().unwrap();
    assert_eq!(duplicates.len(), 1, "{result}");
    assert_eq!(duplicates[0]["kind"], "accounting_fingerprint", "{result}");
    assert_eq!(
        verification_status(&result, line.vouchers.len()),
        "verification_incomplete"
    );
}

#[test]
fn fingerprint_only_verification_requires_a_post_mark_voucher() {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-mark".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let observed = |alter_id| ReadVoucher {
        remote_id: None,
        guid: Some("fingerprint-observed-guid".to_string()),
        alter_id: Some(alter_id),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: None,
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    assert_eq!(
        verify_observed_batch(&line, &[observed(10)]).expect("verification result")["vouchers"][0]
            ["status"],
        "not_attributable"
    );
    // A concurrent manual voucher can have the same accounting contents
    // after the build mark without ever importing this batch's file.
    let after = verify_observed_batch(&line, &[observed(11)]).expect("verification result");
    assert_eq!(after["vouchers"][0]["status"], "matching_content_observed");
    assert_eq!(after["vouchers"][0]["attribution"], "not_established");
    assert_eq!(
        after["vouchers"][0]["not_observed"],
        json!(["effective_date"])
    );
    assert_eq!(after["counts"]["posted_verified"], 0);
    assert_eq!(verification_status(&after, 1), "verification_incomplete");
}

/// The content-only review box for a one-voucher batch whose only match is a
/// voucher the verifier read with the batch's content after its build, so not
/// shown to be this post's, with the given cancelled and optional flags. The
/// box is given what production gives it: the unpaged result, with `vouchers`.
fn content_only_box(cancelled: bool, optional: bool) -> String {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-review-box".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let observed = |cancelled, optional| ReadVoucher {
        remote_id: None,
        guid: Some("review-box-guid".to_string()),
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: None,
        voucher_number: None,
        master_id: None,
        cancelled: Some(cancelled),
        optional: Some(optional),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    let result = verify_observed_batch(&line, &[observed(cancelled, optional)])
        .expect("verification result");
    // The tally of rows by status still has the match, in the accounts or not.
    assert_eq!(result["counts"]["matching_content_observed"], 1, "{result}");
    assert_eq!(
        result["vouchers"][0]["accounting_effective"],
        !cancelled && !optional,
        "{result}"
    );
    content_review::review_preview(&line, ledger::ReviewedBinding::Refused, &result)
        .replace('\n', " ")
}

/// #2261: the box says a voucher is in the book only for a match that is in
/// the accounts. A cancelled match is not.
#[test]
fn the_content_review_box_does_not_count_a_cancelled_match_as_in_the_book() {
    let text = content_only_box(true, false);
    assert!(
        text.contains("found, for 0 of the 1 voucher sent,"),
        "{text}"
    );
    let live = content_only_box(false, false);
    assert!(
        live.contains("found, for 1 of the 1 voucher sent,"),
        "{live}"
    );
}

/// #2261: the same for an optional match.
#[test]
fn the_content_review_box_does_not_count_an_optional_match_as_in_the_book() {
    let text = content_only_box(false, true);
    assert!(
        text.contains("found, for 0 of the 1 voucher sent,"),
        "{text}"
    );
}

#[test]
fn fingerprint_fallback_consumes_an_observed_voucher_once_per_batch() {
    let input = admitted_payload();
    let mut duplicate = input.vouchers[0].clone();
    duplicate.bridge_txn_id = "txn-duplicate".to_string();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-fingerprint-once".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string(), "txn-duplicate".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![input.vouchers[0].clone(), duplicate],
    };
    let observed = ReadVoucher {
        remote_id: None,
        guid: Some("posted-guid".to_string()),
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: None,
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    let result = verify_observed_batch(&line, &[observed]).expect("verification result");
    assert_eq!(result["counts"]["matching_content_observed"], 1);
    assert_eq!(result["counts"]["posted_verified"], 0);
    assert_eq!(result["counts"]["not_found"], 1);
    assert_eq!(result["vouchers"][0]["ambiguous_within_batch"], true);
    assert_eq!(result["vouchers"][1]["status"], "not_found");
    assert_eq!(
        result["ambiguous_within_batch"],
        json!(["txn-001", "txn-duplicate"])
    );
}

#[test]
fn tagged_matches_are_reserved_and_consumed_independently_of_batch_order() {
    let input = admitted_payload();
    let mut duplicate = input.vouchers[0].clone();
    duplicate.bridge_txn_id = "txn-duplicate".to_string();
    let mut line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-fingerprint-once".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string(), "txn-duplicate".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![input.vouchers[0].clone(), duplicate],
    };
    let observed = ReadVoucher {
        remote_id: None,
        guid: Some("posted-guid".to_string()),
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".to_string()),
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    for reverse in [false, true] {
        if reverse {
            line.vouchers.reverse();
        }
        let result = verify_observed_batch(&line, std::slice::from_ref(&observed))
            .expect("verification result");
        assert_eq!(result["counts"]["posted_verified"], 1);
        assert_eq!(verification_status(&result, 2), "verification_incomplete");
        for row in result["vouchers"].as_array().expect("voucher results") {
            assert_eq!(
                row["status"],
                if row["bridge_txn_id"] == "txn-001" {
                    "posted_verified"
                } else {
                    "not_found"
                }
            );
        }
    }
}

#[test]
fn narration_tag_verification_requires_a_post_mark_voucher() {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-tag-mark".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(7),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let observed = |alter_id| ReadVoucher {
        remote_id: Some("posted-1".to_string()),
        guid: Some("posted-guid".to_string()),
        alter_id: Some(alter_id),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".to_string()),
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    let before = verify_observed_batch(&line, &[observed(10)]).expect("pre-mark tag");
    assert_eq!(before["vouchers"][0]["status"], "not_attributable");
    assert_eq!(
        before["vouchers"][0]["reason"],
        "tag_precedes_pre_import_voucher_mark"
    );
    assert_eq!(
        verify_observed_batch(&line, &[observed(11)]).expect("post-mark tag")["vouchers"][0]
            ["status"],
        "posted_verified"
    );
}

#[test]
fn verification_compares_amounts_numerically_and_preserves_real_divergence() {
    let mut input = admitted_payload();
    for entry in &mut input.vouchers[0].entries {
        entry.amount = ImportAmount::parse("0012.50").unwrap();
    }
    payload_verdict(&input).expect("leading zeros satisfy the input contract");
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-tag-mark".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(7),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let observed = |alter_id| ReadVoucher {
        remote_id: Some("posted-1".to_string()),
        guid: Some("posted-guid".to_string()),
        alter_id: Some(alter_id),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".to_string()),
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.500".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    let matching = observed(11);
    let result = verify_observed_batch(&line, std::slice::from_ref(&matching))
        .expect("numeric verification");
    assert_eq!(result["vouchers"][0]["status"], "posted_verified");
    let mut divergent = matching;
    divergent.entries[0].amount = "-12.51".to_string();
    let result = verify_observed_batch(&line, &[divergent]).expect("numeric divergence");
    assert_eq!(result["vouchers"][0]["status"], "posted_divergent");
    assert_eq!(result["vouchers"][0]["alter_id"], 11);
    // The entry differences show the batch's amount in canonical form, as the book's side is
    // (#1872): `0012.50` is `12.5` there, not the text it was saved with.
    let diffs = result["vouchers"][0]["diffs"].as_array().unwrap();
    let entries = diffs
        .iter()
        .find_map(|diff| diff.get("entries"))
        .expect("the entries differ");
    assert_eq!(entries["expected"][0]["amount"], "12.5");
    assert_eq!(entries["expected"][1]["amount"], "12.5");
}

/// The fingerprint production matches by is the canonical one (#1872): a batch voucher saved
/// with `0012.50` is `12.5`, signed as a debit `-12.5`, and equals the same voucher saved as
/// `12.50`. The pin in `agent_import_amount_pin_tests.rs` holds the received-text function
/// beside it.
#[test]
fn a_batch_voucher_is_matched_by_the_canonical_form_of_its_amounts() {
    let voucher = |amount: &str| {
        let mut voucher = admitted_payload().vouchers[0].clone();
        for entry in &mut voucher.entries {
            entry.amount = ImportAmount::parse(amount).unwrap();
        }
        voucher
    };
    assert_eq!(
        canonical_entry_fingerprint(&voucher("0012.50")),
        ["Bank|12.5|No", "Expense|-12.5|Yes"]
    );
    assert_eq!(
        canonical_entry_fingerprint(&voucher("0012.50")),
        canonical_entry_fingerprint(&voucher("12.50"))
    );
    assert_ne!(
        canonical_entry_fingerprint(&voucher("12.50")),
        canonical_entry_fingerprint(&voucher("12.51"))
    );
}

#[test]
fn verified_import_vouchers_require_observed_effective_accounting_flags() {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "batch-accounting-state".to_string(),
        company_guid: GUID.to_string(),
        company: None,
        txn_ids: vec!["txn-001".to_string()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260902"),
        sha256: "hash".to_string(),
        built_at: now(),
        status: "built".to_string(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".to_string(),
            value: Some(10),
            master_value: Some(7),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let observed = ReadVoucher {
        remote_id: Some("posted-1".to_string()),
        guid: Some("posted-guid".to_string()),
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".to_string()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".to_string()),
        voucher_number: None,
        master_id: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![
            ReadEntry {
                ledger: "Expense".to_string(),
                amount: "-12.50".to_string(),
                is_deemed_positive: "Yes".to_string(),
            },
            ReadEntry {
                ledger: "Bank".to_string(),
                amount: "12.50".to_string(),
                is_deemed_positive: "No".to_string(),
            },
        ],
    };
    assert_eq!(
        verify_observed_batch(&line, std::slice::from_ref(&observed)).expect("effective voucher")
            ["vouchers"][0]["status"],
        "posted_verified"
    );
    for (cancelled, optional, reason) in [
        (Some(true), Some(false), "voucher_cancelled"),
        (Some(false), Some(true), "voucher_optional"),
        (Some(true), Some(true), "voucher_cancelled"),
    ] {
        let mut ineffective = observed.clone();
        ineffective.cancelled = cancelled;
        ineffective.optional = optional;
        let result =
            verify_observed_batch(&line, &[ineffective]).expect("ineffective voucher result");
        assert_eq!(result["vouchers"][0]["status"], "posted_not_effective");
        assert_eq!(result["vouchers"][0]["reason"], reason);
        assert_eq!(
            result["vouchers"][0]["not_observed"],
            json!(["effective_date"])
        );
        assert_eq!(result["counts"]["posted_not_effective"], 1);
    }
    // An optional voucher keeps its entries (observed once, 2026-09-26), so a
    // change to them still diverges. A cancelled one loses them (bridge#758),
    // so only its header is compared: the cancel alone shows no diff, and a
    // re-date before the cancel still shows while it stays inside the read
    // window, which is widened here to hold it.
    let mut changed = observed.clone();
    changed.entries[0].amount = "-12.51".to_string();
    let mut optional = changed.clone();
    optional.optional = Some(true);
    let result = verify_observed_batch(&line, &[optional]).expect("changed optional voucher");
    assert_eq!(result["vouchers"][0]["status"], "posted_divergent");
    let mut cancelled = changed;
    cancelled.cancelled = Some(true);
    cancelled.entries.clear();
    for (date, diffs) in [("20260901", json!([])), ("20260902", json!(["date"]))] {
        let mut redated = cancelled.clone();
        redated.date = bridge_tally_core::TallyDate::parse(date).unwrap();
        verification_window_identities(
            &ImportReadSource::admit(vec![redated.clone()]).unwrap(),
            line.date_from.as_str(),
            line.date_to.as_str(),
        )
        .expect("a date the windowed read can return");
        let result = verify_observed_batch(&line, &[redated]).expect("cancelled voucher");
        let item = &result["vouchers"][0];
        assert_eq!(item["status"], "posted_not_effective", "{result}");
        assert_eq!(item["reason"], "voucher_cancelled", "{result}");
        assert_eq!(item["diffs"], diffs, "{result}");
    }
    let mut missing = observed;
    missing.optional = None;
    assert_eq!(
        verify_observed_batch(&line, &[missing]),
        Err(VoucherReadCode::AccountingStateNotObserved.into())
    );
}

#[test]
fn the_oversized_window_codes_match_the_transport_vocabulary() {
    use bridge_tally_transport::TallyTransportError;
    // The splitter matches these as literals. Pin them to what the transport
    // actually emits, so renaming a transport code cannot silently stop an
    // oversized window from being retried in halves — which would turn a
    // recoverable read back into a hard failure with no test going red.
    assert!(super::super::is_window_too_large_code(
        TallyTransportError::RequestTimedOut.safe_code()
    ));
    assert!(super::super::is_window_too_large_code(
        TallyTransportError::ResponseTooLarge {
            limit: 32 * 1024 * 1024,
            declared_by_peer: false,
        }
        .safe_code()
    ));
    // Scope guard: a failure splitting cannot fix must not trigger a retry.
    for unrelated in [
        TallyTransportError::ConnectionFailed.safe_code(),
        TallyTransportError::RequestFailed.safe_code(),
        "agent_runtime_read_failed",
        "agent_read_protocol_invalid",
    ] {
        assert!(
            !super::super::is_window_too_large_code(unrelated),
            "{unrelated} must not be retried by splitting"
        );
    }
}

#[test]
fn company_high_water_mark_refuses_voucher_scan_shapes_and_preserves_attribution_boundary() {
    assert_eq!(
        company_high_water_mark(&json!({"vouchers":[{"alter_id":999}]})),
        Err(ImportBuildCode::MarkUnobserved)
    );
    let mark =
        company_high_water_mark(&json!({"altvchid":10,"altmstid":7})).expect("company high water");
    assert_eq!(mark.kind, "company_high_water");
    assert_eq!(mark.value, Some(10));
    assert_eq!(mark.master_value, Some(7));
}

#[test]
fn only_the_empty_book_parse_failure_is_named_distinctly() {
    // An empty book is the one cause with a next step the caller can take.
    assert_eq!(
        pre_import_mark_refusal(CompanyCheckpointCode::VoucherCheckpointNotObserved.into()),
        ImportBuildCode::EmptyBookFirstImport
    );
    // Every other cause parse_company_high_water can report must keep the
    // general refusal. Enumerated rather than sampled: promoting any of these
    // would tell a caller its book is empty when Bridge simply could not read
    // the response, and the documented remedy — post a first voucher — would
    // then be wrong advice acted on against a book that already has some.
    for cause in [
        FailureCode::from(CompanyCheckpointCode::MasterCheckpointNotObserved),
        crate::agent::failure_code::AgentToolCode::VoucherCheckpointInvalid.into(),
        CompanyCheckpointCode::MasterCheckpointInvalid.into(),
        ReadCode::ReadProtocolInvalid.into(),
        CompanyCheckpointCode::HighWaterIdentityAbsent.into(),
        CompanyCheckpointCode::HighWaterIdentityAmbiguous.into(),
    ] {
        assert_eq!(
            pre_import_mark_refusal(cause),
            ImportBuildCode::MarkUnobserved,
            "{} must not be reported as an empty book",
            cause.as_str()
        );
    }
}

#[test]
fn verification_unescapes_every_record_text_node_before_fingerprinting() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><GUID>guid-escape</GUID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><NARRATION>Party &amp; Co &lt;quoted&gt; &quot;name&quot; &#x26;</NARRATION><ALLLEDGERENTRIES.LIST><LEDGERNAME>R&amp;D &lt;Lab&gt; &quot;A&quot; &#38;</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-12.50</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let observed = parse_import_vouchers(xml, "guid").expect("escaped export parses");
    assert_eq!(
        observed.rows[0].narration.as_deref(),
        Some("Party & Co <quoted> \"name\" &")
    );
    assert_eq!(observed.rows[0].entries[0].ledger, "R&D <Lab> \"A\" &");
}

#[test]
fn verification_rejects_unknown_entities_in_ledger_and_narration_fragments() {
    for xml in [
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><ALLLEDGERENTRIES.LIST><LEDGERNAME>A&bogus;B</LEDGERNAME></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>",
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><NARRATION>A&bogus;B</NARRATION></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>",
    ] {
        assert_eq!(
            parse_import_vouchers(xml, CAPTURED_GUID),
            Err(ImportVerificationCode::ExportInvalid.into())
        );
    }
}

#[test]
fn verification_rejects_incomplete_ledger_entries() {
    for entry in [
        "<AMOUNT>-12.50</AMOUNT><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>",
        "<LEDGERNAME>Expense</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>",
        "<LEDGERNAME>Expense</LEDGERNAME><AMOUNT>-12.50</AMOUNT>",
    ] {
        let xml = format!(
            "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><ALLLEDGERENTRIES.LIST>{entry}</ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
        );
        assert_eq!(
            parse_import_vouchers(&xml, CAPTURED_GUID),
            Err(ImportVerificationCode::ExportInvalid.into())
        );
    }
}

#[test]
fn optional_voucher_number_is_rendered_only_when_valid_and_supplied() {
    let mut input = admitted_payload();
    input.vouchers[0].voucher_number = Some("PV-0001".to_string());
    let rendered = render_import_xml(
        &crate::synthetic_company_name("Book"),
        &input.vouchers,
        "batch-render",
    );
    assert!(rendered.contains("<VOUCHERNUMBER>PV-0001</VOUCHERNUMBER>"));
    assert_eq!(rendered.matches("<VOUCHERNUMBER>").count(), 1);
    input.vouchers[0].voucher_number = Some("bad$number".to_string());
    assert_eq!(
        payload_verdict(&input),
        Err(ImportPayloadCode::NumberInvalid.into())
    );
}

#[test]
fn voucher_number_length_counts_unicode_characters_and_preserves_safety_checks() {
    assert_eq!(
        voucher_input_schema()["properties"]["vouchers"]["items"]["properties"]["voucher_number"]
            ["maxLength"],
        32
    );
    let eleven = "क".repeat(11);
    assert_eq!(eleven.chars().count(), 11);
    assert_eq!(eleven.len(), 33);
    let mut input = captured_catalogue_payload();
    for number in [eleven, "क".repeat(32), "A".repeat(32), "PV 1".to_string()] {
        input.vouchers[0].voucher_number = Some(number);
        assert_eq!(payload_verdict(&input), Ok(()));
    }
    for (number, code) in [
        ("क".repeat(33), ImportPayloadCode::NumberInvalid),
        ("A".repeat(33), ImportPayloadCode::NumberInvalid),
        ("bad$number".into(), ImportPayloadCode::NumberInvalid),
        ("PV-1 ".into(), ImportPayloadCode::NumberInvalid),
        (" PV-1".into(), ImportPayloadCode::NumberInvalid),
        ("PV-1\u{a0}".into(), ImportPayloadCode::NumberInvalid),
        (" ".into(), ImportPayloadCode::NumberInvalid),
        ("bad\nnumber".into(), ImportPayloadCode::TextInvalid),
        ("bad\u{007f}number".into(), ImportPayloadCode::TextInvalid),
        (String::new(), ImportPayloadCode::TextInvalid),
    ] {
        input.vouchers[0].voucher_number = Some(number);
        assert_eq!(payload_verdict(&input), Err(code.into()));
    }
}

#[test]
fn a_number_read_back_without_its_end_space_is_a_voucher_number_diff() {
    // Tally read a Journal numbered "M9P-S1 " back as "M9P-S1" (§9.8,
    // 2026-10-15). Verification compares the number verbatim, so such a
    // voucher reads as diverged even when Tally created it as sent: the
    // reason a carried number with an end space is refused before any file.
    let mut expected = admitted_payload().vouchers[0].clone();
    expected.voucher_type = VoucherType::Journal;
    expected.narration = None;
    expected.voucher_number = Some("PV-1 ".into());
    let read = |number: &str| ReadVoucher {
        remote_id: None,
        guid: Some("synthetic-guid-1".into()),
        master_id: None,
        alter_id: Some(11),
        date: expected.date.clone(),
        voucher_type: Some("Journal".into()),
        narration: None,
        voucher_number: Some(number.into()),
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: Vec::new(),
    };
    let diffs = |number: &str| {
        verification::voucher_diffs(
            &expected,
            &read(number),
            true,
            verification::WrittenNarration::Untagged,
        )
    };
    assert!(
        diffs("PV-1 ").is_empty(),
        "read back as sent, nothing differs"
    );
    assert_eq!(diffs("PV-1"), vec![json!("voucher_number")]);
    // A number that folds alike for the absence check (#2162 item 11) is
    // still another number after a post.
    assert_eq!(diffs("PV-01 "), vec![json!("voucher_number")]);
}

#[test]
fn text_that_would_read_back_changed_is_refused_before_posting() {
    // The agent readers rewrite a literal U+FFFD followed by `#`, digits and
    // `;` (`agent_voucher_parse_tests`'s
    // `a_literal_replacement_character_that_looks_like_a_marker_reads_back_escaped`
    // measures it on a capture), so such a value could never verify — but only
    // on a field something compares: the voucher number and a ledger name
    // (`voucher_diffs`), and the narration (a native post's span binding,
    // byte for byte). The reference is never compared, so the same sequence
    // there is invisible to verification and stays admitted.
    let mut input = admitted_captured_payload();
    assert_eq!(payload_verdict(&input), Ok(()));
    for text in ["A\u{fffd}#5;", "\u{fffd}#65533;"] {
        let mut changed = input.clone();
        changed.vouchers[0].voucher_number = Some(text.to_string());
        assert_eq!(
            payload_verdict(&changed),
            Err(ImportPayloadCode::TextInvalid.into()),
            "{text:?}"
        );
        let mut changed = input.clone();
        changed.vouchers[0].entries[0].ledger = text.to_string();
        assert_eq!(
            payload_verdict(&changed),
            Err(ImportPayloadCode::EntryInvalid.into()),
            "{text:?}"
        );
        // The narration is refused at build, or the post's binding would be
        // refused for good; a saved batch holding it is still admitted for
        // review and reconciliation. The reference, which nothing compares,
        // stays admitted.
        let mut changed = input.clone();
        changed.vouchers[0].narration = Some(text.to_string());
        assert_eq!(payload_verdict(&changed), Ok(()), "{text:?}");
        assert_eq!(
            refuse_rewritten_narration(&changed.vouchers),
            Err(ImportPayloadCode::TextInvalid),
            "{text:?}"
        );
        let mut changed = input.clone();
        changed.vouchers[0].reference = Some(text.to_string());
        assert_eq!(payload_verdict(&changed), Ok(()), "{text:?}");
    }
    // A replacement character on its own, and reference-looking text the
    // writer escapes, read back unchanged and stay admissible everywhere.
    for text in ["A\u{fffd}B", "\u{fffd}#x5;", "&#4; Primary", "A\u{fffd}#"] {
        let mut changed = input.clone();
        changed.vouchers[0].voucher_number = Some(text.to_string());
        assert_eq!(payload_verdict(&changed), Ok(()), "{text:?}");
        input.vouchers[0].narration = Some(text.to_string());
        assert_eq!(payload_verdict(&input), Ok(()), "{text:?}");
        assert_eq!(
            refuse_rewritten_narration(&input.vouchers),
            Ok(()),
            "{text:?}"
        );
    }
}

/// A narration holding a character that draws nothing (`draws_nothing`) is
/// refused when the batch is built and before a native POST, while a saved
/// batch holding one is still admitted for review. The joiners Indic spellings
/// need, and the reference, stay admitted.
#[test]
fn a_narration_holding_a_character_that_draws_nothing_is_refused_before_posting() {
    let input = admitted_captured_payload();
    for text in [
        "Paid \u{202E}Primary",
        "Paid \u{2066}Primary\u{2069}",
        "Paid\u{200B}Primary",
        "\u{FEFF}Paid Primary",
        "Paid Primary\u{E0041}",
    ] {
        let mut changed = input.clone();
        changed.vouchers[0].narration = Some(text.to_string());
        assert_eq!(payload_verdict(&changed), Ok(()), "{text:?}");
        assert_eq!(
            refuse_rewritten_narration(&changed.vouchers),
            Err(ImportPayloadCode::TextInvalid),
            "{text:?}"
        );
        let mut changed = input.clone();
        changed.vouchers[0].reference = Some(text.to_string());
        assert_eq!(payload_verdict(&changed), Ok(()), "{text:?}");
        assert_eq!(
            refuse_rewritten_narration(&changed.vouchers),
            Ok(()),
            "{text:?}"
        );
    }
    let mut changed = input.clone();
    changed.vouchers[0].narration =
        Some("\u{0915}\u{094D}\u{200D}\u{0937} \u{0930}\u{200C}".to_string());
    assert_eq!(refuse_rewritten_narration(&changed.vouchers), Ok(()));
}

/// `reads_back_as_other_text` escapes the value with `quick_xml::escape::escape`
/// before it marks references. quick-xml 0.42 also writes a carriage return as
/// `&#13;` there, which 0.41 left raw (bridge#1198), so these answers were
/// measured on 0.41 and pinned before the library moves.
#[test]
fn text_with_a_carriage_return_or_replacement_character_reads_back_as_measured() {
    // A carriage return, alone or beside a replacement character, and
    // reference-looking text the escape turns into `&amp;`, read back as
    // written.
    for text in [
        "\r",
        "\r\n",
        "\r\r",
        "Ledger\r",
        "Ledger\r\n",
        "A\rB",
        "Paid & <vendor>\r\n",
        "\u{fffd}",
        "\u{fffd}\r",
        "\u{fffd}\r\n",
        "\r\u{fffd}",
        "\u{fffd}\r#13;",
        "&#13;",
        "&#13;\r",
        "\r&#4;",
        "\u{fffd}&#13;",
    ] {
        assert!(!reads_back_as_other_text(text), "{text:?}");
    }
    // A replacement character directly followed by `#`, digits and `;` is
    // rewritten by the readers, whether or not a carriage return is beside it.
    for text in [
        "\u{fffd}#13;",
        "\u{fffd}#13;\r",
        "\r\u{fffd}#13;",
        "\r\u{fffd}#5;",
    ] {
        assert!(reads_back_as_other_text(text), "{text:?}");
    }
}

#[test]
fn batch_company_tuple_rejects_a_same_guid_different_book() {
    let company = |books_from: &str| bridge_tally_protocol::TallyCompany {
        name: "Bridge Book".to_string(),
        guid: Some(GUID.to_string()),
        company_number: Some("1".to_string()),
        books_from: Some(books_from.to_string()),
    };
    let original = import_company_tuple(&company("20260401")).expect("complete tuple");
    let different_book = import_company_tuple(&company("20270401")).expect("complete tuple");
    assert_ne!(original, different_book);
}

#[tokio::test]
async fn simulator_verification_is_independent_of_the_output_row_limit() {
    for max_rows in [1, 2, 10] {
        let simulator =
            SequenceSimulator::spawn(qualified_import_cycle_plans()).expect("simulator");
        let directory = tempfile::tempdir().expect("temporary data directory");
        let server = Server::new(super::super::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".to_string(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().to_path_buf(),
            max_rows,
            max_bytes: 200_000,
            redaction: super::super::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        let built = server
            .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("json"))
            .await
            .expect("build");
        let batch_id = built.payload["result"]["batch_id"]
            .as_str()
            .expect("batch id")
            .to_string();
        assert_eq!(built.payload["result"]["identity_scheme"], "batch_v1");
        let saved = server
            .latest_import_snapshot(&batch_id)
            .unwrap()
            .unwrap()
            .batch;
        assert!(matches!(
            saved.identity_scheme,
            Some(ImportIdentityScheme::BatchV1)
        ));
        assert_eq!(saved.txn_ids, ["txn-001", "txn-002"]);
        assert_eq!(
            built.payload["result"]["live_evidence"],
            json!([{"observation":"synthetic_lab_readback",
                "report":"docs/agent/ASSESSMENT-2026-09-06.md",
                "voucher_types":["Journal"]}])
        );
        assert!(directory
            .path()
            .join("imports")
            .join(format!("{batch_id}.xml"))
            .exists());
        let proof = server
            .verify_import(&json!({"company_guid":CAPTURED_GUID,"batch_id":batch_id}))
            .await
            .expect("verify");
        // These historical replay rows have caller-selected raw tags. They can
        // corroborate contents but cannot prove attribution to this fresh batch.
        assert_eq!(proof.payload["result"]["counts"]["posted_verified"], 0);
        assert_eq!(
            proof.payload["result"]["counts"]["matching_content_observed"],
            2
        );
        assert!(server.current_proof_paths(
            proof.payload["result"]["batch_id"]
                .as_str()
                .expect("batch id")
        )[1]
        .exists());
        // 50 before the pre-flight volume bound, plus the six legs of the one
        // high-water read verify_import now makes (protocol reference §11c).
        assert_eq!(
            simulator.finish().expect("requests").len(),
            56 + BUILD_NUMBERING_PLANS
        );
    }
}

/// A V2 catalogue answer with every ledger's flag set here: the names in
/// `bill_wise` Yes, every other No.
///
/// A REGRESSION DOUBLE over a live capture (AGENTS.md P1): only the flag column
/// is rewritten; names, GUIDs, parents and layout are the capture's. It
/// exercises the build's and the post's own rules. What Tally answers to the
/// V2 request is pinned on the captures themselves
/// (`agent_import_bill_wise_tests.rs`, `tests/standard_ledger_catalogue_rows.rs`).
pub(super) fn with_bill_wise_flags(catalogue: &str, bill_wise: &[&str]) -> String {
    const OPEN: &str = "<LEDGER NAME=\"";
    const FLAG: &str = "<ISBILLWISEON TYPE=\"Logical\">";
    let mut out = String::with_capacity(catalogue.len());
    let mut rest = catalogue;
    while let Some(start) = rest.find(OPEN) {
        let after = &rest[start + OPEN.len()..];
        let name = &after[..after.find('"').expect("a ledger name closes")];
        let name = name
            .replace("&amp;", "&")
            .replace("&quot;", "\"")
            .replace("&#13;", "\r")
            .replace("&#10;", "\n");
        let row_end = after.find("</LEDGER>").expect("a ledger closes");
        let flag_at = after[..row_end]
            .find(FLAG)
            .expect("a V2 row carries its flag")
            + FLAG.len();
        let flag_end = flag_at + after[flag_at..].find('<').expect("the flag closes");
        out.push_str(&rest[..start + OPEN.len() + flag_at]);
        out.push_str(if bill_wise.contains(&name.as_str()) {
            "Yes"
        } else {
            "No"
        });
        out.push_str(&after[flag_end..row_end]);
        rest = &after[row_end..];
    }
    out.push_str(rest);
    out
}

/// A test's own UUID: version 4, the RFC 4122 variant, and `serial` in the
/// low bits, every other bit zero. Built rather than written, so the import
/// tests carry no UUID literal for the merge gate's privacy scan to classify.
pub(super) fn sentinel_uuid(serial: u16) -> Uuid {
    Uuid::from_u128(0x4000_8000_0000_0000_0000 | u128::from(serial))
}

/// A batch id of the build's own shape (`bridge-` and a UUID) on
/// [`sentinel_uuid`].
pub(super) fn sentinel_batch_id(serial: u16) -> String {
    format!("bridge-{}", sentinel_uuid(serial))
}

/// The GUID Tally gave the one company named `name` in a captured company
/// list, read from the capture so that no test types a lab book's GUID.
pub(super) fn captured_company_guid(company_list: &str, name: &str) -> String {
    let companies = bridge_tally_protocol::parse_companies_from_collection(company_list).unwrap();
    let mut named = companies.iter().filter(|row| row.name == name);
    let company = named.next().expect("a company of that name");
    assert!(named.next().is_none(), "one company named {name}");
    company.guid.clone().expect("the company's GUID")
}

fn utf16le(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

/// DERIVED, not Tally's bytes: the answer to the rates read the code sends for
/// the invoice of the lab's W18 sittings (`pilot-lab-w18`), which names
/// `BRIDGE Svc 4D 5%` where `BP/26-27/0010` names `BRIDGE Svc 998313 5%`. The
/// W18 catalogue is byte-equal to the catalogue the lab read with the
/// four-parent answer on 21 Oct 2026 and again on 31 Oct 2026, when that answer
/// came back byte for byte the same (`pilot-lab-ledger-rates-scoped-hsn`), so
/// this is that answer cut to the invoice's six ledgers by [`rates_cut_to`].
pub(super) fn w18_scoped_rates_hsn() -> String {
    rates_cut_to(
        &utf16le(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-scoped-hsn.utf16le.xml")),
        &W18_INVOICE_LEGS,
    )
}

/// The ledgers of the W18 invoice `BP/26-27/0040`.
pub(super) const W18_INVOICE_LEGS: [&str; 6] = [
    "BRIDGE Walk-in",
    "BRIDGE Svc 4D 5%",
    "BRIDGE Svc 998314 5%",
    "BRIDGE CGST 2.5%",
    "BRIDGE SGST 2.5%",
    "BRIDGE Round Off",
];

/// DERIVED, not Tally's bytes: `answer` with every ledger row whose name is not
/// in `names` removed, with the whitespace after it. That is what the rate read
/// restricted to those ledgers by GUID (#1331) answers on the book that gave
/// `answer`: on 31 Oct 2026 the lab's answers to it, for five and for four of an
/// invoice's ledgers, were byte for byte its answer to the four-parent read cut
/// this way (`a_guid_answer_is_the_parent_answer_cut_to_the_named_rows`). Each
/// name keeps exactly one row.
pub(super) fn rates_cut_to(answer: &str, names: &[&str]) -> String {
    let mut out = answer.to_string();
    let mut kept = Vec::new();
    let mut at = 0;
    while let Some(start) = out[at..].find("<LEDGER NAME=\"").map(|found| found + at) {
        let end = start + out[start..].find("</LEDGER>").unwrap() + "</LEDGER>".len();
        let name = ledger_row_names(&out[start..end]).remove(0);
        if names.contains(&name.as_str()) {
            kept.push(name);
            at = end;
        } else {
            let rest = &out[end..];
            let after = end + rest.len() - rest.trim_start_matches([' ', '\r', '\n', '\t']).len();
            out.replace_range(start..after, "");
            at = start;
        }
    }
    let mut wanted = names.iter().map(ToString::to_string).collect::<Vec<_>>();
    wanted.sort();
    wanted.dedup();
    kept.sort();
    assert_eq!(kept, wanted, "each named ledger keeps exactly one row");
    out
}

/// The ledgers of the lab invoice `BP/26-27/0010`: the customer, two sales
/// ledgers, the two tax ledgers and the round off.
pub(super) const LAB_INVOICE_LEGS: [&str; 6] = [
    "BRIDGE Walk-in",
    "BRIDGE Svc 998313 5%",
    "BRIDGE Svc 998314 5%",
    "BRIDGE CGST 2.5%",
    "BRIDGE SGST 2.5%",
    "BRIDGE Round Off",
];

/// DERIVED, not Tally's bytes: the lab's answer of 21 Oct 2026 to the
/// four-parent rates read with the HSN/SAC fields
/// (`pilot-lab-ledger-rates-scoped-hsn`), cut to the six ledgers of
/// `BP/26-27/0010` by [`rates_cut_to`]: the answer to the read the code sends
/// for that invoice, which names them by GUID. UTF-16LE, as the lab's answers
/// are stored.
pub(super) fn lab_invoice_rates_hsn() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BYTES.get_or_init(|| {
        let answer = utf16le(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-scoped-hsn.utf16le.xml"));
        rates_cut_to(&answer, &LAB_INVOICE_LEGS)
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect()
    })
}

/// DERIVED, not Tally's bytes: a compliance answer of the whole book cut to an
/// invoice's ledgers by [`rates_cut_to`], the answer to the listing the code reads
/// for them by GUID (#1331). On 31 Oct 2026 the lab's answers to those two
/// requests, for five ledgers of this company at 18, 10,018 and 20,018 ledgers,
/// held exactly those rows, each equal to its row of the whole read at 18
/// (`lab/1331-scoped-masters-answers`, g4 and g5). Those answers are not in this
/// tree, so no test holds the cut to them.
fn listing_cut_to(
    cell: &'static std::sync::OnceLock<Vec<u8>>,
    answer: &[u8],
    legs: &[&str],
) -> &'static [u8] {
    cell.get_or_init(|| {
        rates_cut_to(&utf16le(answer), legs)
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect()
    })
}

/// The compliance master answer for `BP/26-27/0010` ([`listing_cut_to`]).
pub(super) fn lab_invoice_listing() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    listing_cut_to(
        &BYTES,
        include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledgers-compliance.utf16le.xml"),
        &LAB_INVOICE_LEGS,
    )
}

/// DERIVED, not Tally's bytes: [`lab_invoice_listing`], as text, with the one
/// dated registration row of `BRIDGE Walk-in` made Regular under `gstin`. The
/// `GSTIN` element is put after `PLACEOFSUPPLY`, where Tally returned it for a
/// Regular customer seeded on the same book (`lab/2162-s13a2-answers`, the
/// `a-s3r-Q-rates` answer). Nothing else in the answer differs.
pub(super) fn lab_invoice_listing_with_walk_in_gstin(gstin: &str) -> String {
    let listing = utf16le(lab_invoice_listing());
    let start = listing.find("<LEDGER NAME=\"BRIDGE Walk-in\"").unwrap();
    let end = start + listing[start..].find("</LEDGER>").unwrap();
    let mut row = listing[start..end].to_string();
    for (from, to) in [
        (
            "<GSTREGISTRATIONTYPE TYPE=\"String\">Unregistered/Consumer</GSTREGISTRATIONTYPE>",
            "<GSTREGISTRATIONTYPE TYPE=\"String\">Regular</GSTREGISTRATIONTYPE>".to_string(),
        ),
        (
            "<PLACEOFSUPPLY TYPE=\"String\">Rajasthan</PLACEOFSUPPLY>",
            format!(
                "<PLACEOFSUPPLY TYPE=\"String\">Rajasthan</PLACEOFSUPPLY><GSTIN TYPE=\"String\">{gstin}</GSTIN>"
            ),
        ),
    ] {
        assert_eq!(row.matches(from).count(), 1, "{from}");
        row = row.replace(from, &to);
    }
    format!("{}{row}{}", &listing[..start], &listing[end..])
}

/// The compliance balance answer for `BP/26-27/0010` ([`listing_cut_to`]).
pub(super) fn lab_invoice_balances() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    listing_cut_to(
        &BYTES,
        include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledgers-paired.utf16le.xml"),
        &LAB_INVOICE_LEGS,
    )
}

/// The compliance master answer for the W18 invoice ([`listing_cut_to`]).
pub(super) fn w18_invoice_listing() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    listing_cut_to(
        &BYTES,
        include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-w18/w18-ledgers-compliance.utf16le.xml"),
        &W18_INVOICE_LEGS,
    )
}

/// The compliance balance answer for the W18 invoice ([`listing_cut_to`]).
pub(super) fn w18_invoice_balances() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    listing_cut_to(
        &BYTES,
        include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-w18/w18-ledgers-paired.utf16le.xml"),
        &W18_INVOICE_LEGS,
    )
}

/// The sha256 of the rates read the code sends for `BP/26-27/0010`: the request
/// the lab answered on 31 Oct 2026 (`pilot-lab-ledger-rates-guid.request`) with
/// only its GUIDs changed to the six ledgers' (DERIVED: the shape is the lab's;
/// the request with these GUIDs was not sent).
pub(super) const LAB_INVOICE_GUID_RATES_SHA256: &str =
    "182f598aafaf333bc8284b6976e664cee00af1eadb5a29bd4f73c295f8601e08";

/// The same for the W18 invoice's six ledgers ([`W18_INVOICE_LEGS`]).
pub(super) const W18_INVOICE_GUID_RATES_SHA256: &str =
    "a7ced791a7af67b3bcda6de614970891ebfb1ff82da8b9a580fafc6e12b654b2";

#[test]
fn the_lab_invoice_rates_request_is_the_captured_one_with_its_guids() {
    let captured = utf16le(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-guid.request.utf16le.xml"));
    let formula = |suffixes: &[&str]| {
        suffixes
            .iter()
            .map(|suffix| format!("$GUID = \"6b43e498-430c-4d5c-bfef-d32e2ab93c85-0000{suffix}\""))
            .collect::<Vec<_>>()
            .join(" OR ")
    };
    let five = formula(&["00d0", "00d3", "00d5", "00d7", "00d8"]);
    assert_eq!(captured.matches(&five).count(), 1);
    for (suffixes, pinned) in [
        (
            ["00d0", "00d1", "00d2", "00d4", "00d6", "00d8"],
            LAB_INVOICE_GUID_RATES_SHA256,
        ),
        (
            ["00d0", "00d2", "00d4", "00d6", "00d8", "00e5"],
            W18_INVOICE_GUID_RATES_SHA256,
        ),
    ] {
        let six = captured.replace(&five, &formula(&suffixes));
        let bytes = six
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        assert_eq!(crate::agent::sha256_hex(&bytes), pinned);
    }
}

/// The month reads of the pilot book's financial year 2026-27 (row 2162-M1,
/// part A, 9 Nov 2026; fixtures/agent/pilot-lab/PROVENANCE.md): each month's
/// first and last day, the SHA-256 of the request the lab sent for it, and
/// Tally's answer. Ten months held no voucher and answered byte-identically.
pub(super) fn lab_number_months() -> [(&'static str, &'static str, &'static str, &'static [u8]); 12]
{
    let empty: &'static [u8] = include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-numbers-empty-month.utf16le.xml");
    let august: &'static [u8] = include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-numbers-2026-08.utf16le.xml");
    let september: &'static [u8] = include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-numbers-2026-09.utf16le.xml");
    [
        (
            "20260401",
            "20260430",
            "c247b44f63d3d3107f1a4eec8bb6e98f2ef163ddae0c9969d97b40fe59679ebc",
            empty,
        ),
        (
            "20260501",
            "20260531",
            "a4afaa7bee760457d8c199c8a83bdd9a69f1bf73f246bf868ad89f095426d518",
            empty,
        ),
        (
            "20260601",
            "20260630",
            "2ebf04a727ddfdc48d028b340fade10d88e18279069bbb2374645197af71ed5c",
            empty,
        ),
        (
            "20260701",
            "20260731",
            "80f2ca5df0fd1035956d95df44a34ab790e8105b0ec69121de325f2f8a9e3e9d",
            empty,
        ),
        (
            "20260801",
            "20260831",
            "b226ad52af00b919a62d9c29e2d2e6db0fe1ad4071fbe2a97da3a82852c23d26",
            august,
        ),
        (
            "20260901",
            "20260930",
            "9e6ff4c88df3af12f8c6be5d2b4abaf6d1cae133a0eea406b75c86af70990447",
            september,
        ),
        (
            "20261001",
            "20261031",
            "54e5fcb963d3d547c71d5aa61b242f39a5737120353a8832c5ca2e49ccc99853",
            empty,
        ),
        (
            "20261101",
            "20261130",
            "84fb20ef3ed1065e7c4534113287143d2cb36846b391770d9aa6466d2bfa8381",
            empty,
        ),
        (
            "20261201",
            "20261231",
            "e6df4cf0d2133d0d681ee074fce020391828ce4733614e2d3965c24035914dac",
            empty,
        ),
        (
            "20270101",
            "20270131",
            "3ff8a263528b18baabdfdaa8ad0457d8ff1f236782c1bbd43e7bfe8cfd40cb10",
            empty,
        ),
        (
            "20270201",
            "20270228",
            "a8fbb5f9cd443928bd430a481c4da1cf0040255f5c9e43901351b2a22d43d292",
            empty,
        ),
        (
            "20270301",
            "20270331",
            "45d1541630cc938e63c1733f97d280e9eba94ee40fcb70ac48c5e2fccdddb4af",
            empty,
        ),
    ]
}

/// DERIVED, not Tally's bytes: the pilot book's August answer
/// ([`lab_number_months`]) with the one `VOUCHER` row of `BP/26-27/0010`
/// removed, as UTF-16LE. The replays post that invoice as a new one, and the
/// book read on 9 Nov already held it. Nothing else in the answer differs.
pub(super) fn lab_numbers_august_without_0010() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BYTES.get_or_init(|| {
        august_without_0010(&utf16le(lab_number_months()[4].3))
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect()
    })
}

fn august_without_0010(august: &str) -> String {
    let marker = "<VOUCHERNUMBER>BP/26-27/0010</VOUCHERNUMBER>";
    assert_eq!(august.matches(marker).count(), 1);
    let at = august.find(marker).unwrap();
    let start = august[..at].rfind("<VOUCHER ").unwrap();
    let end = at + august[at..].find("</VOUCHER>").unwrap() + "</VOUCHER>".len();
    // The row's own line break goes with it.
    let end = end + august[end..].len() - august[end..].trim_start_matches(['\r', '\n']).len();
    format!("{}{}", &august[..start], &august[end..])
}

/// The month reads the code renders for the pilot book's year are the requests
/// the lab sent (row 2162-M1), and the derived August differs from the
/// captured one by exactly the row of `BP/26-27/0010`.
#[test]
fn the_lab_month_reads_are_the_sent_ones_and_the_derived_august_drops_one_row() {
    for (from, to, pinned, _) in lab_number_months() {
        let rendered = invoice::render_invoice_window_numbers_request(
            &bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new(
                "BRIDGE PILOT LAB",
            )
            .unwrap(),
            InvoiceClass::Sales,
            (&stored_date(from), &stored_date(to)),
        );
        let sent = [0xFF, 0xFE]
            .into_iter()
            .chain(rendered.encode_utf16().flat_map(u16::to_le_bytes))
            .collect::<Vec<u8>>();
        assert_eq!(crate::agent::sha256_hex(&sent), pinned, "{from}");
    }
    let august = utf16le(lab_number_months()[4].3);
    let derived = utf16le(lab_numbers_august_without_0010());
    let rows = |xml: &str| xml.matches("<VOUCHER ").count();
    assert_eq!((rows(&august), rows(&derived)), (40, 39));
    assert!(!derived.contains("BP/26-27/0010"));
    assert!(derived.contains("<VOUCHERNUMBER>BP/26-27/0009</VOUCHERNUMBER>"));
    // Put back, the row restores the captured bytes.
    let at = august
        .find("<VOUCHERNUMBER>BP/26-27/0010</VOUCHERNUMBER>")
        .unwrap();
    let start = august[..at].rfind("<VOUCHER ").unwrap();
    assert_eq!(&derived[..start], &august[..start]);
    assert!(august.ends_with(&derived[start..]));
}

/// The cut [`rates_cut_to`] makes is, on the lab's own bytes, Tally's answer to
/// the read by GUID: the four-parent answer of 31 Oct 2026 cut to the lab
/// invoice's five ledgers, and to four of them, equals the answers the lab gave
/// that day to the GUID filter naming those ledgers (the four-ledger request
/// also named a GUID the book does not hold, which added nothing).
#[test]
fn a_guid_answer_is_the_parent_answer_cut_to_the_named_rows() {
    let parents = utf16le(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-scoped-hsn.utf16le.xml"));
    let five = [
        "BRIDGE Walk-in",
        "BRIDGE Goods 18%",
        "BRIDGE CGST 9%",
        "BRIDGE SGST 9%",
        "BRIDGE Round Off",
    ];
    assert_eq!(
        rates_cut_to(&parents, &five),
        utf16le(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-guid.utf16le.xml"))
    );
    assert_eq!(
        rates_cut_to(&parents, &five[..4]),
        utf16le(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-guid-one-absent.utf16le.xml"))
    );
}

/// The names of the `<LEDGER NAME="…">` rows of an answer, in answer order.
fn ledger_row_names(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<LEDGER NAME=\"") {
        let from = at + "<LEDGER NAME=\"".len();
        out.push(rest[from..from + rest[from..].find('"').unwrap()].to_string());
        rest = &rest[from..];
    }
    out
}

/// BRIDGE PILOT LAB's GUID, from its captured company list.
pub(super) fn pilot_lab_guid() -> String {
    captured_company_guid(
        &utf16le(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-extent.utf16le.xml")),
        "BRIDGE PILOT LAB",
    )
}

/// WR2 Unicode Lab's GUID, from its captured company list.
pub(super) fn wr2_lab_guid() -> String {
    captured_company_guid(
        include_str!(
            "../crates/bridge-tally-protocol/tests/fixtures/company_list_after_split.utf8.xml"
        ),
        "WR2 Unicode Lab",
    )
}

#[test]
fn a_sentinel_uuid_is_a_version_4_uuid_carrying_only_its_serial() {
    let id = sentinel_uuid(0x1a);
    assert_eq!(id.get_version_num(), 4);
    assert_eq!(id.get_variant(), uuid::Variant::RFC4122);
    assert_eq!(id.as_u128() & 0xffff, 0x1a);
    assert_eq!(id.as_u128() & !0xffff, sentinel_uuid(0).as_u128());
    assert_ne!(sentinel_uuid(0xa), sentinel_uuid(0xb));
    assert_eq!(
        sentinel_batch_id(0x1a),
        format!("bridge-{}", id.hyphenated())
    );
    assert!(valid_batch_id(&sentinel_batch_id(0x1a)));
}

/// The pilot lab's GUID read from the new capture is the company every object
/// of an older capture of the same book belongs to: Tally names each object
/// `<company GUID>-<serial>`.
#[test]
fn the_pilot_labs_captured_guid_is_the_company_of_an_older_pilot_capture() {
    let guid = pilot_lab_guid();
    let older = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/ledger_gst_details_live.utf16le.xml"
    ));
    let objects = older.matches("<GUID TYPE=\"String\">").count();
    let of_this_company = older
        .matches(&format!("<GUID TYPE=\"String\">{guid}-"))
        .count();
    assert_eq!((objects, of_this_company), (14, 14));
    assert_ne!(wr2_lab_guid(), guid);
}

/// The captured list with the lab's own row repeated: two companies of one
/// name give no GUID rather than the first one's.
#[test]
#[should_panic(expected = "one company named WR2 Unicode Lab")]
fn a_name_two_companies_carry_has_no_guid() {
    let list = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/company_list_after_split.utf8.xml"
    );
    let start = list.find("<COMPANY NAME=\"WR2 Unicode Lab\"").unwrap();
    let end = start + list[start..].find("</COMPANY>").unwrap() + "</COMPANY>".len();
    let doubled = format!("{}{}", &list[..end], &list[start..]);
    captured_company_guid(&doubled, "WR2 Unicode Lab");
}

#[test]
#[should_panic(expected = "a company of that name")]
fn a_company_absent_from_the_captured_list_has_no_guid() {
    captured_company_guid(
        include_str!(
            "../crates/bridge-tally-protocol/tests/fixtures/company_list_after_split.utf8.xml"
        ),
        "BRIDGE PILOT LAB",
    );
}

/// The import cycle with its two ledger catalogue answers (offsets 5 and 7) the
/// V2 answer the import family reads (#1234): the same book, each
/// ledger's `ISBILLWISEON` in the row, none of them bill-wise. Every other
/// reader of the cycle keeps the V1 answers.
fn import_family_cycle_plans() -> Vec<ScenarioPlan> {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let catalogue = with_bill_wise_flags(
        &String::from_utf16(&words).expect("captured native V2 catalogue"),
        &[],
    );
    let mut plans = import_cycle_plans();
    for index in [5, 7] {
        plans[index].fixture = Fixture::SyntheticXml(catalogue.clone());
    }
    plans
}

fn import_cycle_plans() -> Vec<ScenarioPlan> {
    let company = format!("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY NAME=\"WR2 Unicode Lab\"><GUID>{CAPTURED_GUID}</GUID><COMPANYNUMBER>1</COMPANYNUMBER><BOOKSFROM>20260401</BOOKSFROM></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>");
    // Replay byte-exact live catalogue; only the simulator inputs adapt to it.
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let ledgers = String::from_utf16(&words).expect("captured native catalogue");
    let premark = format!("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY><GUID>{CAPTURED_GUID}</GUID><ALTVCHID>10</ALTVCHID><ALTMSTID>7</ALTMSTID></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>");
    let status = "<RESPONSE>TallyPrime Server is Running</RESPONSE>".to_string();
    let readback = concat!(
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>",
        "<VOUCHER REMOTEID=\"tally-assigned-1\"><DATE>20260901</DATE><VOUCHERNUMBER>PV-1</VOUCHERNUMBER><VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><GUID>61c6de69-1748-461c-ad3f-162cb949df9f-00000001</GUID><MASTERID>1</MASTERID><ALTERID>12</ALTERID><NARRATION>Paid &amp; settled [BRIDGE:txn-001]</NARRATION><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ALLLEDGERENTRIES.LIST><LEDGERNAME>Bridge Nested Debtor WR4</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-12.50</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>12.50</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER>",
        "<VOUCHER REMOTEID=\"tally-assigned-2\"><DATE>20260902</DATE><VOUCHERNUMBER>RV-1</VOUCHERNUMBER><VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><GUID>61c6de69-1748-461c-ad3f-162cb949df9f-00000002</GUID><MASTERID>2</MASTERID><ALTERID>13</ALTERID><NARRATION>[BRIDGE:txn-002]</NARRATION><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-7.50</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>WR2 Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>7.50</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
    )
    .to_string();
    vec![
        company.clone(),
        status.clone(),
        company.clone(),
        status.clone(),
        company.clone(),
        ledgers.clone(),
        status.clone(),
        ledgers,
        status.clone(),
        company.clone(),
        company.clone(),
        premark.clone(),
        status.clone(),
        premark.clone(),
        status.clone(),
        company.clone(),
        company.clone(),
        status.clone(),
        company.clone(),
        status.clone(),
        // verify_import's pre-flight volume bound (protocol reference §11c)
        // reads the voucher high-water mark before the window. Ten vouchers
        // cannot exceed the budget, so the window is then read whole.
        company.clone(),
        premark.clone(),
        status.clone(),
        premark,
        status.clone(),
        company.clone(),
        company.clone(),
        readback.clone(),
        status.clone(),
        readback.clone(),
        status.clone(),
        company.clone(),
        company.clone(),
        readback.clone(),
        status.clone(),
        readback,
        status.clone(),
        company,
    ]
    .into_iter()
    .map(|xml| {
        if xml == status {
            ScenarioPlan::new(Fixture::ProductStatus(
                tally_protocol_simulator::ProductStatus::TallyPrime,
            ))
            .with_framing(ResponseFraming::ContentLength)
        } else {
            ScenarioPlan::new(Fixture::SyntheticXml(xml))
                .with_encoding(WireEncoding::Utf16Le)
                .with_framing(ResponseFraming::ContentLength)
        }
    })
    .collect()
}

#[test]
fn import_catalogue_fixture_is_byte_exact_live_capture() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue.utf16le.xml"
    );
    let metadata: Value = serde_json::from_str(include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue.json"
    ))
    .unwrap();
    assert_eq!(bytes.len(), 13_060);
    assert_eq!(
        sha256_hex(bytes),
        "f354993704f0feddc27a46d73b4ca10787b6028d9f385d8323994b18e5b34e0f"
    );
    assert_eq!(
        metadata["fixture_sha256"],
        metadata["source_response_sha256"]
    );
    assert_eq!(metadata["fixture_sha256"], sha256_hex(bytes));
    assert_eq!(metadata["transformation"], json!([]));
}

#[path = "agent_recovery_tests.rs"]
mod recovery_tests;

#[test]
fn native_cmpinfo_counter_does_not_become_an_import_verification_voucher() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let xml = String::from_utf16(&words).expect("captured UTF-16LE response");
    assert!(parse_import_vouchers(&xml, CAPTURED_GUID)
        .expect("native empty verification collection")
        .rows
        .is_empty());
}

#[test]
fn native_captured_import_readback_keeps_direct_amounts_and_padded_identifiers() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-three-vouchers.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let xml = String::from_utf16(&words).expect("captured UTF-16LE response");
    let rows = parse_import_vouchers(&xml, CAPTURED_GUID).expect("captured native readback");
    assert_eq!(rows.rows.len(), 3);
    for (row, (id, amount)) in
        rows.rows
            .iter()
            .zip([(1, "-101.01"), (2, "-102.02"), (3, "-103.03")])
    {
        assert_eq!(row.alter_id, Some(id));
        assert_eq!(row.entries.len(), 2);
        assert_eq!(row.entries[0].amount, amount);
    }
}

/// Binds one name against a fabricated catalogue and returns its rendered row.
fn one_master_match(wanted: &str, catalogue: &[&str]) -> Value {
    let catalogue = catalogue
        .iter()
        .map(|name| (*name).to_string())
        .collect::<Vec<_>>();
    requested_master_report(
        &requested_masters(&[wanted.to_string()]).expect("fabricated name parses"),
        &catalogue,
    )
    .expect("fabricated catalogue binds")
    .remove(0)
}

#[test]
fn master_match_bounds_suggestions_before_copying_names_and_preserves_ambiguity() {
    let catalogue = (0..100)
        .map(|index| format!("Ledger {index:03}"))
        .collect::<Vec<_>>();
    let borrowed = catalogue.iter().map(String::as_str).collect::<Vec<_>>();
    // A name reaching a whole family distinguishes none of it. Measured against
    // live books, listing an arbitrary capped slice omitted the right master
    // about a third of the time, so the family is counted and not listed.
    let matched = one_master_match("Ledger", &borrowed);
    assert_eq!(matched["match_state"], "near_miss");
    assert_eq!(
        matched["reason"],
        "master_binding_no_discriminating_candidate"
    );
    assert_eq!(matched["candidate_count"], 100);
    // The prefix family was fully materialized even though its names are
    // deliberately withheld from the listing, so this is an exact union.
    assert_eq!(matched["candidate_count_is_lower_bound"], false);
    assert_eq!(matched["candidates_truncated"], true);
    assert!(matched["candidates"].as_array().unwrap().is_empty());
    // A family inside the bound is still listed in full.
    let small = (0..5)
        .map(|index| format!("Small {index:02}"))
        .collect::<Vec<_>>();
    let small_ref = small.iter().map(String::as_str).collect::<Vec<_>>();
    let listed = one_master_match("Small", &small_ref);
    assert_eq!(listed["candidates"].as_array().unwrap().len(), 5);
    assert_eq!(
        one_master_match("Ledger 099", &borrowed)["match_state"],
        "exact"
    );
    // A single pathological live name is bounded by bytes before it is copied
    // into a result, and its true count is still reported.
    let huge = format!("Large{}", "x".repeat(8192));
    let limited = one_master_match("Large", &[huge.as_str()]);
    assert_eq!(limited["match_state"], "near_miss");
    assert_eq!(limited["candidate_count"], 1);
    // The agent's own byte cap can shorten a complete core listing, while
    // the core count remains exact; this field describes count uncertainty,
    // not whether this consumer copied every candidate name.
    assert_eq!(limited["candidate_count_is_lower_bound"], false);
    assert_eq!(limited["candidates_truncated"], true);
    assert!(limited["candidates"].as_array().unwrap().is_empty());
    assert!(!limited.to_string().contains(&huge));
}

#[test]
fn a_catalogue_that_was_never_read_refuses_instead_of_reporting_everything_missing() {
    // "Nobody read the ledger list out of Tally first" is the recorded cause
    // of the one failed engagement, so an empty catalogue must not look like
    // an answer. P5: nothing-found and request-failed stay distinguishable.
    assert_eq!(
        requested_master_report(
            &requested_masters(&["Bank".to_string()]).expect("valid"),
            &[]
        ),
        Err("master_catalog_empty".to_string())
    );
}

#[test]
fn an_embedded_identifier_decides_where_the_name_offers_wrong_candidates() {
    // Fabricated from a placeholder alphabet: the live ledger carries a number
    // the operator typed into its name, and the requested name matches no live
    // spelling. The number is the key; the name is a hint.
    let matched = one_master_match(
        "GAMMA. EPSILON 5550000001",
        &["GAMMA (5550000001)", "GAMMA ALPHA", "GAMMA BETA"],
    );
    assert_eq!(matched["match_state"], "identifier");
    assert_eq!(
        matched["exact_live_spelling"][super::super::PARTY_NAME_MARKER],
        "GAMMA (5550000001)"
    );
}

#[test]
fn a_near_miss_never_names_a_live_spelling_and_retains_its_identity() {
    let matched = one_master_match(
        "PARTY 5550000001",
        &["ALPHA (5550000001)", "BETA (5550000001)"],
    );
    assert_eq!(matched["match_state"], "near_miss");
    assert_eq!(matched["reason"], "master_binding_identifier_conflict");
    assert!(matched.get("exact_live_spelling").is_none());
    assert_eq!(matched["candidate_count"], 2);
    assert_eq!(matched["candidate_count_is_lower_bound"], false);
    assert_eq!(
        matched["unresolved_identity"][0]["value"][super::super::PARTY_NAME_MARKER],
        "5550000001"
    );
}

#[test]
fn nothing_defensible_is_reported_missing_with_no_candidate() {
    let matched = one_master_match("Zeta Placeholder", &["Bank", "Cash"]);
    assert_eq!(matched["match_state"], "missing");
    assert_eq!(matched["reason"], "master_binding_no_candidate");
    assert!(matched["candidates"].as_array().unwrap().is_empty());
}

#[test]
fn import_recovery_guidance_names_the_state_and_next_safe_read() {
    let identifier = one_master_match("GAMMA 5550000001", &["GAMMA (5550000001)"]);
    assert_eq!(identifier["match_state"], "identifier");
    assert!(identifier.get("reason").is_none());
    let guidance = master_recovery_guidance(&[
        identifier,
        serde_json::json!({"match_state":"missing"}),
        serde_json::json!({"match_state":"near_miss"}),
    ]);
    assert!(guidance.contains("exact_live_spelling"));
    assert!(guidance.contains("legitimate ledger externally"));
    assert!(guidance.contains("explicitly select"));
    assert!(guidance.contains("update the payload to each confirmed exact live spelling"));
    assert!(guidance.contains("validate_masters again before building"));
}

/// A book may legitimately hold a ledger named across two lines. The catalogue
/// carries that name verbatim -- it is a fact about the book -- while the
/// proposal side still refuses a control character, because a caller's name is
/// input. The gap between those two correct rules is a spelling the tool can
/// report but the caller cannot send back.
///
/// Telling them to copy it anyway failed the *entire* batch: `requested_masters`
/// collects into one Result and refuses on the first bad name, so one such
/// ledger takes every voucher in the request down with it.
#[test]
fn a_live_spelling_imports_cannot_accept_is_not_offered_for_copying() {
    let two_line = "GAMMA 5550000002\r\nSecond Line";
    let matched = one_master_match("GAMMA 5550000002", &[two_line]);

    assert_eq!(
        matched["match_state"], "identifier",
        "the ledger still binds on its embedded identifier"
    );
    // Party names are wrapped in the egress marker, so read through it rather
    // than off the field.
    assert_eq!(
        matched["exact_live_spelling"][super::super::PARTY_NAME_MARKER].as_str(),
        Some(two_line),
        "the book's own spelling is still reported verbatim, because it is what the book holds"
    );
    assert_eq!(
        matched["importable"], false,
        "but it is marked as one the import side will refuse"
    );

    let guidance = master_recovery_guidance(&[matched]);
    assert!(
        !guidance.contains("copy exact_live_spelling"),
        "the tool must not instruct a caller to copy a spelling that fails the whole batch"
    );
    assert!(
        guidance.contains("rename it in Tally"),
        "and must say what the operator can actually do instead"
    );
}

/// The ordinary identifier match is unaffected: its spelling is copyable and is
/// still offered.
#[test]
fn an_importable_live_spelling_is_still_offered_for_copying() {
    let matched = one_master_match("GAMMA 5550000001", &["GAMMA (5550000001)"]);
    assert_eq!(matched["match_state"], "identifier");
    assert_eq!(matched["importable"], true);
    let guidance = master_recovery_guidance(&[matched]);
    assert!(guidance.contains("copy exact_live_spelling"));
    assert!(!guidance.contains("rename it in Tally"));
}

#[tokio::test]
async fn import_bounds_distinct_ledger_names_before_tally_without_reducing_voucher_limit() {
    let mut repeated = payload();
    repeated.vouchers = (0..1000)
        .map(|index| {
            let mut voucher = repeated.vouchers[0].clone();
            voucher.bridge_txn_id = format!("txn-{index}");
            voucher
        })
        .collect();
    assert_eq!(payload_verdict(&repeated), Ok(()));
    let mut unique = repeated.clone();
    unique.vouchers.truncate(100);
    for (index, voucher) in unique.vouchers.iter_mut().enumerate() {
        voucher.entries[0].ledger = format!("Synthetic Ledger {index}");
    }
    let mut at_limit = unique.clone();
    at_limit.vouchers.pop();
    assert_eq!(payload_verdict(&at_limit), Ok(()));
    assert_eq!(
        payload_verdict(&unique),
        Err(ImportPayloadCode::UniqueLedgerLimitExceeded.into())
    );
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool_response("build_import_xml", serde_json::to_value(unique).unwrap())
        .await;
    assert_eq!(
        response.value["structuredContent"]["result"]["error"]["code"],
        "voucher_unique_ledger_limit_exceeded"
    );
    assert_eq!(response.value["structuredContent"]["evidence"]["bytes"], 0);
    assert!(!directory.path().join("imports").exists());
}

#[path = "agent_wire_evidence_tests.rs"]
mod wire_evidence_tests;

#[path = "agent_import_ledger_tests.rs"]
mod compact_ledger_tests;

#[path = "agent_failure_tests.rs"]
mod failure_tests;

#[path = "agent_import_boundary_tests.rs"]
mod boundary_tests;

#[path = "agent_import_multiplicity_tests.rs"]
mod multiplicity_tests;

/// The L1 capture's batch and verification rows (#806): L1A-050 was
/// cancelled (voucher 352) and its content entered again by hand (353).
fn l1_reentry_line_and_rows() -> (ImportLedgerLine, Vec<ReadVoucher>) {
    let journal = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/l1-reentry-journal.jsonl"
    );
    let line = serde_json::from_str(journal.lines().next().expect("the built batch")).unwrap();
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/l1-reentry-import-verification.utf16le.xml"
    );
    let xml = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let rows = parse_import_vouchers(&xml, "17a10910-773c-42c6-bd66-7bba9a392536")
        .unwrap()
        .rows;
    (line, rows)
}

/// Only effective, unmarked rows that no batch voucher took are copies of a
/// cancelled voucher (#806), and at most five are listed while the count stays
/// exact. Each variant is the captured re-entry, 353, under another identity.
#[test]
fn only_effective_unmarked_rows_count_as_copies_of_a_cancelled_voucher() {
    let (line, rows) = l1_reentry_line_and_rows();
    let re_entry = rows
        .iter()
        .find(|row| row.alter_id == Some(1790))
        .expect("the captured re-entry")
        .clone();
    let variant = |at: u64, change: fn(&mut ReadVoucher)| {
        let mut row = re_entry.clone();
        row.alter_id = Some(at);
        row.master_id = Some(at.to_string());
        row.guid = Some(format!("17a10910-773c-42c6-bd66-7bba9a392536-{at:08x}"));
        row.remote_id = row.guid.clone();
        change(&mut row);
        row
    };
    let cancelled_item = |rows: &[ReadVoucher]| {
        let verified = verify_observed_batch(&line, rows).unwrap();
        let item = verified["vouchers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["bridge_txn_id"] == "L1A-050")
            .unwrap()
            .clone();
        assert_eq!(item["status"], "posted_not_effective");
        (
            item,
            verified["counts"]["cancelled_with_effective_copy"].clone(),
        )
    };
    let (item, count) = cancelled_item(&rows);
    assert_eq!(item["effective_copies_observed"]["count"], 1);
    assert_eq!(count, 1);
    for change in [
        (|row: &mut ReadVoucher| {
            row.narration =
                Some("manual re-entry [BRIDGE:00000000-0000-4000-8000-000000000806]".into());
        }) as fn(&mut ReadVoucher),
        |row| row.cancelled = Some(true),
        |row| row.optional = Some(true),
    ] {
        let mut more = rows.clone();
        more.push(variant(3000, change));
        let (item, count) = cancelled_item(&more);
        assert_eq!(item["effective_copies_observed"]["count"], 1, "{item}");
        assert_eq!(count, 1);
    }
    let mut many = rows.clone();
    // Appended out of AlterID order, so the listed five are sorted, not as found.
    many.extend((3001..=3006).rev().map(|at| variant(at, |_| {})));
    let (item, count) = cancelled_item(&many);
    let copies = &item["effective_copies_observed"];
    assert_eq!(copies["count"], 7, "{item}");
    assert_eq!(count, 1);
    let alter_ids = copies["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["alter_id"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(alter_ids, [1790, 3001, 3002, 3003, 3004], "{item}");
}

/// A copy must carry the cancelled voucher's own content and be left over by
/// the rest of the batch (#806, from #1221's review): a re-entry with another
/// amount, sign, ledger or date is not one, a copy another batch voucher of
/// the same content took is not one, and one below the pre-import mark is
/// listed and flagged.
#[test]
fn a_copy_must_carry_the_cancelled_vouchers_own_content_left_unconsumed() {
    let (line, rows) = l1_reentry_line_and_rows();
    let re_entry = rows
        .iter()
        .find(|row| row.alter_id == Some(1790))
        .expect("the captured re-entry")
        .clone();
    let variant = |at: u64, change: &dyn Fn(&mut ReadVoucher)| {
        let mut row = re_entry.clone();
        row.alter_id = Some(at);
        // An identity no captured row holds, even where AlterID is below
        // the captured range.
        let id = 900_000 + at;
        row.master_id = Some(id.to_string());
        row.guid = Some(format!("17a10910-773c-42c6-bd66-7bba9a392536-{id:08x}"));
        row.remote_id = row.guid.clone();
        change(&mut row);
        row
    };
    let item_of = |line: &ImportLedgerLine, rows: &[ReadVoucher], txn: &str| {
        let verified = verify_observed_batch(line, rows).expect("verified");
        let item = verified["vouchers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["bridge_txn_id"] == txn)
            .unwrap()
            .clone();
        (item, verified["counts"].clone())
    };
    // Another amount, sign, ledger or date: the same voucher in every other
    // respect, so only the fingerprint keeps it out.
    let changes: [&dyn Fn(&mut ReadVoucher); 4] = [
        &|row| {
            for entry in &mut row.entries {
                entry.amount = entry.amount.replace("50.00", "60.00");
            }
        },
        &|row| {
            for entry in &mut row.entries {
                entry.amount = if entry.amount.starts_with('-') {
                    entry.amount.trim_start_matches('-').to_string()
                } else {
                    format!("-{}", entry.amount)
                };
                entry.is_deemed_positive = if entry.is_deemed_positive == "Yes" {
                    "No".into()
                } else {
                    "Yes".into()
                };
            }
        },
        &|row| {
            for entry in &mut row.entries {
                if entry.ledger == "Cash" {
                    entry.ledger = "Petty Cash".into();
                }
            }
        },
        &|row| row.date = bridge_tally_core::TallyDate::parse("20260618").unwrap(),
    ];
    for change in changes {
        let mut rows = rows.clone();
        rows.retain(|row| row.alter_id != Some(1790));
        rows.push(variant(3000, change));
        let (item, counts) = item_of(&line, &rows, "L1A-050");
        assert_eq!(item["effective_copies_observed"]["count"], 0, "{item}");
        assert_eq!(counts["cancelled_with_effective_copy"], 0);
    }
    // Another batch voucher of the same content takes the copy first.
    let mut twinned = line.clone();
    let mut twin = twinned
        .vouchers
        .iter()
        .find(|voucher| voucher.bridge_txn_id == "L1A-050")
        .unwrap()
        .clone();
    twin.bridge_txn_id = "L1A-051".into();
    twinned.vouchers.push(twin);
    let (item, counts) = item_of(&twinned, &rows, "L1A-050");
    assert_eq!(
        item["effective_copies_observed"],
        json!({"count":0,"entries":[],"attribution":"not_established","ambiguous_within_batch":true}),
        "{item}"
    );
    assert_eq!(counts["cancelled_with_effective_copy"], 0);
    let (took, _) = item_of(&twinned, &rows, "L1A-051");
    assert_eq!(took["status"], "matching_content_observed", "{took}");
    assert_eq!(
        took["guid"],
        "17a10910-773c-42c6-bd66-7bba9a392536-000006b8"
    );
    // A copy below the pre-import mark (1738) is listed and flagged.
    let mut below = rows.clone();
    below.push(variant(1700, &|_| {}));
    let (item, _) = item_of(&line, &below, "L1A-050");
    let entries = &item["effective_copies_observed"]["entries"];
    assert_eq!(item["effective_copies_observed"]["count"], 2, "{item}");
    assert_eq!(entries[0]["alter_id"], 1700, "{item}");
    assert_eq!(entries[0]["before_pre_import_mark"], true, "{item}");
    assert_eq!(entries[1]["before_pre_import_mark"], false, "{item}");
    // A copy read with no AlterID cannot be placed against the mark. (With
    // no mark at all nothing is attributed, so no item is cancelled.)
    let mut no_alter_id = rows.clone();
    no_alter_id.retain(|row| row.alter_id != Some(1790));
    no_alter_id.push(variant(3000, &|row| row.alter_id = None));
    let (item, _) = item_of(&line, &no_alter_id, "L1A-050");
    assert_eq!(item["effective_copies_observed"]["count"], 1, "{item}");
    assert_eq!(
        item["effective_copies_observed"]["entries"][0]["before_pre_import_mark"],
        Value::Null,
        "{item}"
    );
    // An optional voucher is not cancelled: it keeps its entries and carries
    // no copy field at all.
    let mut optional = rows.clone();
    let cancelled = optional
        .iter_mut()
        .find(|row| row.alter_id == Some(1789))
        .unwrap();
    cancelled.cancelled = Some(false);
    cancelled.optional = Some(true);
    cancelled.entries = re_entry.entries.clone();
    let (item, _) = item_of(&line, &optional, "L1A-050");
    assert_eq!(
        item,
        json!({"bridge_txn_id":"L1A-050","status":"posted_not_effective","marker":"narration_tag",
            "reason":"voucher_optional","voucher_number":"352",
            "guid":"17a10910-773c-42c6-bd66-7bba9a392536-000006b7","master_id":"1719","alter_id":1789})
    );
}

fn verify_observed_batch(
    line: &ImportLedgerLine,
    rows: &[ReadVoucher],
) -> Result<Value, FailureCode> {
    verify_batch(
        line,
        &ImportReadSource::admit(rows.to_vec())?,
        Attribution::Tag,
    )
}

#[tokio::test]
async fn built_batch_guidance_matches_the_saved_native_admission() {
    // Posting on admits a batch of 2 under the same setting (#1090). With
    // posting off the build still asks at the batch cap, so a batch of 2 is
    // one the setting would give a route, not a one-voucher refusal.
    for (writes_enabled, voucher_count, numbered, native) in [
        (true, 1, false, true),
        (true, 2, false, true),
        (true, 1, true, false),
        (false, 1, false, false),
        (false, 2, false, false),
        (false, 1, true, false),
    ] {
        let simulator = SequenceSimulator::spawn(whole_build(build_numbering_plans(&[])))
            .expect("captured build plan");
        let directory = tempfile::tempdir().unwrap();
        let server = Server::new(crate::agent::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().into(),
            max_rows: 10,
            max_bytes: 200_000,
            redaction: crate::agent::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::from_enabled(writes_enabled),
            master_writes_enabled: false,
            audit_enabled: false,
        });
        let mut input = captured_catalogue_payload();
        input.vouchers.truncate(voucher_count);
        if numbered {
            input.vouchers[0].voucher_number = Some("TEST-1".into());
        }
        let built = server
            .build_import_xml(&serde_json::to_value(input).unwrap())
            .await
            .unwrap();
        let result = &built.payload["result"];
        assert_eq!(result["voucher_count"], voucher_count);
        let next_step = result["next_step"].as_str().unwrap();
        let first = result["warnings"][0].as_str().unwrap();
        // Posting off and a batch the setting would admit: the user is told,
        // and nothing says it will be posted from this chat.
        let would_post = !writes_enabled && !numbered;
        assert_eq!(next_step.starts_with("Call post_import"), native);
        assert_eq!(
            next_step.starts_with("Tell the user that this connection cannot post."),
            would_post,
            "{next_step}"
        );
        assert_eq!(
            next_step.starts_with("Confirm the loaded company matches this batch"),
            !native && !would_post,
            "{next_step}"
        );
        if would_post {
            assert!(
                next_step.contains("Until then: confirm the loaded company matches this batch"),
                "{next_step}"
            );
        }
        if writes_enabled {
            assert!(first.contains("do not call post_import"), "{first}");
        } else {
            assert!(first.contains("Voucher posting is off"), "{first}");
            assert_eq!(first.contains("would still refuse"), numbered, "{first}");
            assert!(
                !first.contains("import_post_requires_one_voucher"),
                "{first}"
            );
        }
        // The company-identity warning is unconditional: present for this
        // Journal-only batch exactly as it would be for a bank one.
        let warnings = result["warnings"]
            .as_array()
            .expect("warnings array")
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect::<Vec<_>>();
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("Confirm the loaded company before importing")),
            "company-identity warning missing from a Journal-only batch: {warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("including a Journal")
                    && warning.contains("verify_import for read-only reconciliation")),
            "unknown-outcome guidance must remain read-only for Journal: {warnings:?}"
        );
        // The check the warning asks for is §9.13's five-element tuple, and
        // the operator can only perform it if the fifth element is visible:
        // endpoint_origin is recorded on the batch and compared on dispatch,
        // but a hand import never reaches that check.
        assert!(
            warnings.iter().any(|warning| warning
                .contains("endpoint origin, name, GUID, company number and books-from, all five")),
            "the identity warning must enumerate the whole tuple: {warnings:?}"
        );
        assert!(
            result["endpoint_origin"].is_string(),
            "the batch must expose the endpoint origin the warning tells the operator to compare"
        );
        // The stale-classification warning is bank-gated and must not appear
        // for a Journal-only batch.
        assert!(
            !warnings
                .iter()
                .any(|warning| warning.contains("Regrouping a ledger afterwards")),
            "stale-classification warning leaked into a Journal-only batch: {warnings:?}"
        );
        // The release-evidence warning is bank-gated too: §9.13's licensed
        // 7.1 Gold measurement has nothing to do with a Journal-only batch.
        assert!(
            !warnings
                .iter()
                .any(|warning| warning.contains("measured on licensed TallyPrime 7.1 Gold only")),
            "release-evidence warning leaked into a Journal-only batch: {warnings:?}"
        );
        assert_eq!(
            simulator.finish().unwrap().len(),
            whole_build(build_numbering_plans(&[])).len()
        );
    }
}

/// bridge#866: the build's warning names the refusal `post_import` returns for
/// that saved batch, not one fixed reason. Each case is a different admission
/// family. Posting on admits a batch of 2 (one setting governs every post,
/// #1090), so a 2-voucher batch is no refusal.
#[tokio::test]
async fn built_batch_warning_names_the_admission_refusal_post_import_returns() {
    // (vouchers, edit, refusal the build must name)
    type Edit = fn(&mut ImportPayload<String>);
    type Refusal = Option<(FailureCode, &'static str)>;
    let cases: [(usize, Edit, Refusal); 3] = [
        (2, |_| {}, None),
        (
            1,
            |input| input.vouchers[0].voucher_number = Some("TEST-1".into()),
            Some((
                ImportPostCode::NumberedJournalUnsupported.into(),
                "import_post_numbered_journal_unsupported",
            )),
        ),
        (
            1,
            |input| input.vouchers[0].narration = Some("line one\u{2028}line two".into()),
            Some((
                crate::agent::failure_code::StockItemCreateCode::ReviewLayoutText.into(),
                "import_review_layout_text",
            )),
        ),
    ];
    for (voucher_count, edit, refusal) in cases {
        let mut input = captured_catalogue_payload();
        input.vouchers.truncate(voucher_count);
        edit(&mut input);
        let simulator = SequenceSimulator::spawn(whole_build(build_numbering_plans(&[])))
            .expect("captured build plan");
        let directory = tempfile::tempdir().unwrap();
        let server = Server::new(crate::agent::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().into(),
            max_rows: 10,
            max_bytes: 200_000,
            redaction: crate::agent::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::On,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        let built = server
            .build_import_xml(&serde_json::to_value(input).unwrap())
            .await
            .unwrap();
        let result = &built.payload["result"];
        let first = result["warnings"][0].as_str().unwrap();
        let batch_id = result["batch_id"].as_str().unwrap();
        match refusal {
            None => assert!(
                first.contains("call post_import; the local user approves it"),
                "{first}"
            ),
            Some((refused, code)) => {
                assert_eq!(refused.as_str(), code);
                assert!(
                    first.contains(&format!("refuse it as {code} (")),
                    "the warning must name {code}: {first}"
                );
                assert!(!first.contains("requires one unnumbered"), "{first}");
                // The saved batch's own admission gives the same code.
                let line = server
                    .latest_import_snapshot(batch_id)
                    .unwrap()
                    .unwrap()
                    .batch;
                assert_eq!(
                    post::admit_saved_voucher(
                        &line,
                        &server.settings.endpoint,
                        post::PostScope::Vouchers,
                        server.post_voucher_limit(post::PostScope::Vouchers),
                    )
                    .err(),
                    Some(refused)
                );
            }
        }
        assert_eq!(
            simulator.finish().unwrap().len(),
            whole_build(build_numbering_plans(&[])).len()
        );
    }
}

/// The count rule in the warning is the batch cap: the build asks at the cap
/// whether posting is on or off, and posting on admits a batch (#866, #1090).
#[test]
fn refusal_reason_states_the_current_voucher_limit() {
    let on = native_post_refusal_reason("import_post_requires_one_voucher");
    assert!(
        on.contains(
            "native posting takes one invoice (a Sales invoice, Credit Note, Debit Note or Purchase), or 1 to 50 vouchers,"
        ),
        "{on}"
    );
    let numbered = native_post_refusal_reason("import_post_numbered_journal_unsupported");
    assert!(numbered.contains("carries its own number"), "{numbered}");
    for code in ["import_review_layout_text", "import_review_format_text"] {
        assert_eq!(
            native_post_refusal_reason(code),
            "the company name, a ledger name or a voucher's own text holds a line break or another character the approval dialog cannot show faithfully (it can show one line break at the very end of a ledger name), or a narration too long for one line holds a run of four or more dashes or a number in brackets, which the dialog keeps for its own dashed line and part labels",
            "{code}"
        );
    }
    let dialog = native_post_refusal_reason("import_review_too_large");
    assert!(
        dialog.contains("does not fit in one native dialog"),
        "{dialog}"
    );
    let too_large = native_post_refusal_reason("import_post_batch_too_large");
    assert!(too_large.contains("(50)"), "{too_large}");
    let unmarked = native_post_refusal_reason("import_review_on_account_unmarked");
    assert!(
        unmarked.contains("without its On Account mark"),
        "{unmarked}"
    );
    // An unlisted code keeps its own name in the warning and a neutral reason.
    let (warnings, _) = build_import_guidance(
        true,
        Some("import_something_new"),
        false,
        false,
        false,
        false,
    );
    assert!(warnings[0]
        .as_str()
        .unwrap()
        .contains("refuse it as import_something_new"));
}

fn corroborate_observed_window(
    observed: &[ReadVoucher],
    corroboration: &[ReadVoucher],
    from: &str,
    to: &str,
) -> Result<(), String> {
    corroborate_verification_window(
        &ImportReadSource::admit(observed.to_vec()).map_err(|code| code.as_str().to_string())?,
        &ImportReadSource::admit(corroboration.to_vec())
            .map_err(|code| code.as_str().to_string())?,
        from,
        to,
    )
}

#[path = "agent_import_source_tests.rs"]
mod source_tests;

#[path = "agent_import_index_tests.rs"]
mod index_tests;

#[path = "agent_import_number_identity_tests.rs"]
mod number_identity_tests;

fn test_duplicates(observed: &[ReadVoucher]) -> Result<Vec<Value>, ImportVerifyCode> {
    let identities = observed
        .iter()
        .map(observed_voucher_identity)
        .collect::<Result<Vec<_>, _>>()?;
    let fingerprints = observed
        .iter()
        .map(|voucher| sha256_json(&observed_fingerprint(voucher, None)))
        .collect::<Vec<_>>();
    Ok(duplicates(observed, &identities, &fingerprints))
}

#[path = "agent_import_qualification_tests.rs"]
mod qualification_tests;

#[path = "agent_import_bank_tests.rs"]
mod bank_tests;

#[path = "agent_import_transfer_flow_tests.rs"]
mod transfer_flow_tests;

#[path = "agent_import_bill_wise_build_tests.rs"]
mod bill_wise_build_tests;

fn qualified_import_cycle_plans() -> Vec<ScenarioPlan> {
    let cycle = import_family_cycle_plans();
    let probe = mode_tests::licensed_import_probe();
    [
        probe.clone(),
        cycle[..16].to_vec(),
        build_numbering_plans(&[]),
        cycle[4..10].to_vec(),
        build_preflight_plans(),
        probe.clone(),
        probe,
        cycle[16..].to_vec(),
    ]
    .concat()
}

/// How many requests the voucher numbering read of a build sends.
pub(super) const BUILD_NUMBERING_PLANS: usize = 14;

/// The requests of a whole build in [`qualified_import_cycle_plans`]: the
/// mode probe, the identity and catalogue, the mark, the numbering read, the
/// catalogue repeat, the preflight and the closing probe.
pub(super) const QUALIFIED_BUILD_REQUESTS: usize = 32 + BUILD_NUMBERING_PLANS;

/// The voucher numbering read a build makes after its mark (bridge#724): the
/// mode probe and identity, the voucher-type masters pair, the numbering pair,
/// and identity and mode again. The types in `manual` read Manual, the rest
/// Automatic.
pub(super) fn build_numbering_plans(manual: &[&str]) -> Vec<ScenarioPlan> {
    build_numbering_plans_probed(manual, &mode_tests::licensed_import_probe())
}

/// [`build_numbering_plans`], its mode probes answered by `probe`.
pub(super) fn build_numbering_plans_probed(
    manual: &[&str],
    probe: &[ScenarioPlan],
) -> Vec<ScenarioPlan> {
    build_numbering_plans_answering(
        super::numbering_fixtures::numbering_answers(CAPTURED_GUID, manual),
        probe,
    )
}

/// The numbering read of a build, answered by `(masters, numbering)`.
pub(super) fn build_numbering_plans_answering(
    (masters, numbering): (String, String),
    probe: &[ScenarioPlan],
) -> Vec<ScenarioPlan> {
    let cycle = import_cycle_plans();
    let (company, status) = (cycle[0].clone(), cycle[1].clone());
    let answer = |body: String| {
        ScenarioPlan::new(Fixture::SyntheticXml(body))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength)
    };
    let mut plans = probe.to_vec();
    plans.push(company.clone());
    for body in [masters, numbering] {
        plans.extend([
            answer(body.clone()),
            status.clone(),
            answer(body),
            status.clone(),
        ]);
    }
    plans.push(company);
    plans.extend(probe.iter().cloned());
    assert_eq!(plans.len(), BUILD_NUMBERING_PLANS);
    plans
}

/// The evidence link a build's numbering read starting at `at` folds into the
/// build's chain: its own chain of the mode probe, the masters pair, the
/// numbering pair and the closing probe. Returns the request and response
/// hashes and the bytes counted.
pub(super) fn numbering_evidence_link(
    observed: &[tally_protocol_simulator::ObservedRequest],
    responses: &[Vec<u8>],
    at: usize,
) -> (String, String, usize) {
    let join = |a: &str, b: &str| sha256_hex(format!("{a}:{b}").as_bytes());
    let request = |i: usize| observed[i].request_body_sha256.clone();
    let response = |i: usize| sha256_hex(&responses[i]);
    let probe_request = |i: usize| join(&request(i), &request(i + 1));
    let probe_response = |i: usize| join(&response(i), &response(i + 1));
    let chain = |probe: &dyn Fn(usize) -> String, one: &dyn Fn(usize) -> String| {
        join(
            &join(&join(&probe(at), &one(at + 3)), &one(at + 7)),
            &probe(at + 12),
        )
    };
    let bytes = responses[at].len()
        + responses[at + 1].len()
        + 2 * responses[at + 3].len()
        + 2 * responses[at + 7].len()
        + responses[at + 12].len()
        + responses[at + 13].len();
    (
        chain(&probe_request, &request),
        chain(&probe_response, &response),
        bytes,
    )
}

fn build_preflight_plans() -> Vec<ScenarioPlan> {
    let captured = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    );
    let empty = String::from_utf16(
        &captured
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let mut plans = import_cycle_plans()[4..10].to_vec();
    for index in [1, 3] {
        plans[index].fixture = Fixture::SyntheticXml(empty.clone());
        plans[index].encoding = WireEncoding::Utf16LeNoBom;
        assert!(
            tally_protocol_simulator::encode(&plans[index].fixture.body(), plans[index].encoding)
                == captured,
            "preflight response must preserve the captured bytes"
        );
    }
    plans
}

#[path = "agent_import_preflight_tests.rs"]
mod preflight_tests;

#[path = "agent_import_mode_tests.rs"]
mod mode_tests;

#[path = "agent_import_invoice_admission_tests.rs"]
mod invoice_admission_tests;

#[path = "agent_import_amount_pin_tests.rs"]
mod amount_pin_tests;

#[path = "agent_import_supplier_bill_answers.rs"]
pub(super) mod supplier_bill_answers;

#[test]
fn voucher_and_import_read_filters_use_literal_dates_independently_of_static_periods() {
    // The recorded Education refusal affected ##SVFromDate/##SVToDate predicates.
    // Guard both production renderers against restoring that dependency; this
    // request test does not simulate or qualify Tally's date behavior.
    let (from, to) = ("20260815", "20260822");
    let typed = (
        &crate::agent::tally_date(from),
        &crate::agent::tally_date(to),
    );
    let company = ValidatedCompanyName::new("Synthetic Book").expect("a valid company name");
    let requests = [
        render_import_verification_read(&company, typed.0, typed.1),
        super::super::render_agent_vouchers(
            &ValidatedCompanyName::new("Synthetic Book").unwrap(),
            typed.0,
            typed.1,
            None,
        ),
    ];
    for request in requests {
        let mut reader = quick_xml::Reader::from_str(&request);
        let mut formulae = Vec::new();
        let mut bounds = BTreeMap::new();
        loop {
            match reader.read_event().unwrap() {
                quick_xml::events::Event::Start(tag) => {
                    let name = tag.name();
                    if name.as_ref() == "SYSTEM" {
                        let text = reader.read_text(name).unwrap();
                        formulae.push(quick_xml::escape::unescape(&text).unwrap().into_owned());
                    } else if matches!(name.as_ref(), "SVFROMDATE" | "SVTODATE") {
                        let value = reader.read_text(name).unwrap().to_string();
                        assert!(bounds
                            .insert(name.as_ref().as_bytes().to_vec(), value)
                            .is_none());
                    }
                }
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        assert_eq!(
            formulae,
            [format!(
                "$Date >= $$Date:\"{from}\" AND $Date <= $$Date:\"{to}\""
            )]
        );
        assert_eq!(
            bounds.get(b"SVFROMDATE".as_slice()).map(String::as_str),
            Some(from)
        );
        assert_eq!(
            bounds.get(b"SVTODATE".as_slice()).map(String::as_str),
            Some(to)
        );
    }
}

#[path = "agent_import_verify_mode_tests.rs"]
mod verify_mode_tests;

#[path = "agent_import_identity_tests.rs"]
mod identity_tests;

#[path = "agent_import_amend_tests.rs"]
pub(super) mod amend_tests;

#[path = "agent_import_text_tests.rs"]
mod text_tests;

#[path = "agent_import_rebuild_warning_tests.rs"]
pub(super) mod rebuild_warning_tests;

#[tokio::test]
async fn dispatched_verification_requires_its_saved_endpoint_before_tally_reads() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    listener
        .set_nonblocking(true)
        .expect("nonblocking listener");
    let endpoint = TallyEndpointConfig {
        host: "127.0.0.1".into(),
        port: listener.local_addr().expect("listener address").port(),
    };
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server = Server::new(super::super::Settings {
        endpoint: endpoint.clone(),
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        batch_id: "batch-dispatched-endpoint".into(),
        identity_scheme: Some(ImportIdentityScheme::BatchV1),
        amends_batch_id: None,
        company_guid: GUID.into(),
        endpoint_origin: Some("http://127.0.0.1:9002".into()),
        company: None,
        txn_ids: vec![],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "hash".into(),
        built_at: now(),
        status: "built".into(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".into(),
            value: Some(1),
            master_value: Some(1),
        },
        vouchers: vec![],
    };
    server.append_import_ledger(&line).expect("saved batch");
    let admission = server.lock_import_admission().expect("admission lock");
    server
        .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&line))
        .expect("durable dispatch intent");
    drop(admission);

    let failure = match server
        .verify_import(&json!({"company_guid":GUID,"batch_id":line.batch_id}))
        .await
    {
        Err(failure) => failure,
        Ok(_) => panic!("mismatched dispatched endpoint must be refused"),
    };
    assert_eq!(failure.code, "import_post_endpoint_mismatch");
    assert!(matches!(
        listener.accept(),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
    ));

    let matching = ImportLedgerLine {
        endpoint_origin: Some(super::super::canonical_loopback_origin(&endpoint).unwrap()),
        ..line.clone()
    };
    assert_eq!(
        validate_dispatched_import_endpoint(&matching, true, &endpoint),
        Ok(())
    );
    let manual = ImportLedgerLine {
        endpoint_origin: None,
        ..line
    };
    assert_eq!(
        validate_dispatched_import_endpoint(&manual, false, &endpoint),
        Ok(())
    );
}

fn persisted_dispatch_response(created: u64, altered: u64) -> ledger::DispatchResponse {
    ledger::DispatchResponse {
        request_sha256: "a".repeat(64),
        response_sha256: "b".repeat(64),
        bytes: 1,
        outcome: Some(
            serde_json::from_value(json!({
                "application_status":"success",
                "counters": {
                    "created":created, "altered":altered, "deleted":0, "ignored":0,
                    "errors":0, "cancelled":0, "exceptions":0, "line_error_count":0
                },
                "exceptions_were_reported":true
            }))
            .unwrap(),
        ),
    }
}

#[test]
fn a_page_splits_verified_from_unverified_rows_and_pages_only_the_verified() {
    let row = |id: &str, status: &str| json!({"bridge_txn_id": id, "status": status});
    let proof = json!({
        "batch_id": "bridge-page-test",
        "counts": {"posted_verified": 3, "not_found": 1},
        "vouchers": [
            row("a", "posted_verified"),
            row("b", "not_found"),
            row("c", "posted_verified"),
            row("d", "posted_verified"),
        ],
        "duplicates": [],
    });
    let page = verification_response_page(&proof, "f".repeat(64).as_str(), 1);
    assert!(page.get("vouchers").is_none());
    assert_eq!(page["unverified_vouchers"], json!([row("b", "not_found")]));
    assert_eq!(page["verified_total"], 3);
    assert_eq!(page["offset"], 1);
    assert_eq!(
        page["items"],
        json!([row("c", "posted_verified"), row("d", "posted_verified")]),
        "from the offset, verified rows only"
    );
    assert_eq!(page["counts"], proof["counts"]);
    assert_eq!(
        page["proof"],
        json!({"batch_id": "bridge-page-test", "sha256": "f".repeat(64)})
    );
}

/// Tally's LINEERROR text is not part of a page's never-cut size: the cap
/// drops it first, so a page that fits without it is admitted, and one that
/// does not fit even without it is refused as before.
#[test]
fn line_error_text_does_not_count_against_a_pages_never_cut_part() {
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server_with = |max_bytes| {
        Server::new(super::super::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: 9,
            },
            data_dir: directory.path().to_path_buf(),
            max_rows: 10,
            max_bytes,
            redaction: super::super::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        })
    };
    let page = json!({"items": [], "dispatch": {"response": {"outcome": {
        "counters": {"line_error_count": 4},
        "tally_line_errors": (0..4)
            .map(|_| json!({"text": "x".repeat(500), "truncated": false}))
            .collect::<Vec<_>>()
    }}}});
    let mut bare = page.clone();
    assert!(super::super::drop_tally_line_error_text(&mut bare));
    let fits_without_text = bare.to_string().len();
    assert!(page.to_string().len() > fits_without_text);
    assert!(server_with(fits_without_text)
        .admit_verification_page(&page)
        .is_ok());
    assert!(server_with(fits_without_text - 1)
        .admit_verification_page(&page)
        .is_err());
    // The final cap agrees: at the admitted size the page comes back whole,
    // without its text, rather than refused.
    let (capped, rows_cut, _) =
        super::super::enforce_response_byte_cap(page.clone(), fits_without_text)
            .expect("the page fits once its text is dropped");
    assert!(!rows_cut);
    assert_eq!(capped, bare);
}

/// A batch with no dispatch intent (a file a person imported by hand) has no
/// mark from before a POST, so its proof measures `alter_id_delta` from the
/// mark recorded when it was built, and says so (#1087).
#[tokio::test]
async fn a_hand_imported_batchs_alter_id_delta_is_measured_from_its_build_mark() {
    let simulator = SequenceSimulator::spawn(qualified_import_cycle_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let built = server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("input"))
        .await
        .expect("build");
    let batch_id = built.payload["result"]["batch_id"]
        .as_str()
        .expect("batch id")
        .to_string();
    server
        .call_tool_response(
            "verify_import",
            json!({"company_guid": CAPTURED_GUID, "batch_id": batch_id}),
        )
        .await;
    let proof: Value =
        serde_json::from_slice(&fs::read(&server.current_proof_paths(&batch_id)[0]).unwrap())
            .unwrap();
    assert_eq!(proof["alter_id_delta"]["from"], "build_mark", "{proof}");
    assert_eq!(
        proof["alter_id_delta"]["before"], proof["pre_import_mark"]["value"],
        "{proof}"
    );
    assert!(proof["pre_import_mark"]["value"].is_u64(), "{proof}");
}

#[tokio::test]
async fn a_verification_is_paged_from_its_persisted_proof_without_reading_tally_again() {
    // bridge#627: a whole-batch response outgrew the agent byte cap.
    let simulator = SequenceSimulator::spawn(qualified_import_cycle_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server_with = |max_bytes| {
        Server::new(super::super::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().to_path_buf(),
            max_rows: 10,
            max_bytes,
            redaction: super::super::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        })
    };
    let server = server_with(200_000);
    let built = server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("input"))
        .await
        .expect("build");
    let batch_id = built.payload["result"]["batch_id"]
        .as_str()
        .expect("batch id")
        .to_string();
    let args = json!({"company_guid": CAPTURED_GUID, "batch_id": batch_id});
    let first = server
        .call_tool_response("verify_import", args.clone())
        .await
        .value;
    let page = &first["structuredContent"]["result"];
    assert_ne!(first["isError"], true, "{first}");
    let [proof_path, _] = server.current_proof_paths(&batch_id);
    let persisted = fs::read(&proof_path).unwrap();
    assert_eq!(
        page["proof"]["sha256"],
        crate::agent::sha256_hex(&persisted)
    );
    assert!(
        page.get("vouchers").is_none(),
        "the rows are split, never both"
    );
    let proof: Value = serde_json::from_slice(&persisted).unwrap();
    let rows = proof["vouchers"].as_array().unwrap();
    let verified = rows
        .iter()
        .filter(|row| row["status"] == "posted_verified")
        .count();
    assert_eq!(page["verified_total"], verified);
    assert_eq!(page["items"].as_array().unwrap().len(), verified);
    assert_eq!(
        page["unverified_vouchers"].as_array().unwrap().len(),
        rows.len() - verified
    );
    assert_eq!(page["verification_status"], proof["verification_status"]);
    assert!(
        page["verification_status"].is_string(),
        "the proof records the status the page repeats"
    );
    let requests = simulator.received();

    // A later page comes from the proof alone: same status, no Tally request.
    let mut next = args.clone();
    next["proof_sha256"] = page["proof"]["sha256"].clone();
    next["offset"] = json!(verified);
    let later = server
        .call_tool_response("verify_import", next.clone())
        .await
        .value;
    let later_page = &later["structuredContent"]["result"];
    assert_ne!(later["isError"], true, "{later}");
    assert_eq!(later_page["items"], json!([]));
    assert_eq!(later_page["counts"], page["counts"]);
    assert_eq!(
        later_page["unverified_vouchers"],
        page["unverified_vouchers"]
    );
    assert_eq!(
        later_page["verification_status"],
        page["verification_status"]
    );
    assert_eq!(later_page["proof"], page["proof"]);
    assert_eq!(
        simulator.received(),
        requests,
        "no Tally request for a later page"
    );

    // This batch was built and never posted by ComplyEaze Bridge, so no page
    // states an outcome: it can still be posted.
    assert!(
        first["structuredContent"].get("headline").is_none(),
        "{first}"
    );
    assert!(
        later["structuredContent"].get("headline").is_none(),
        "{later}"
    );

    // Never cut to fit: the parts that must stay whole refuse, typed.
    // Room for the refusal itself, not for the proof's never-cut part.
    let small = server_with(2_048);
    let refused = small
        .call_tool_response("verify_import", next.clone())
        .await
        .value;
    assert_eq!(
        refused["structuredContent"]["result"]["error"]["code"],
        "verification_too_large_to_report"
    );

    // A page belongs to one verification.
    let mut offset_only = args.clone();
    offset_only["offset"] = json!(1);
    let refused = server
        .call_tool_response("verify_import", offset_only)
        .await
        .value;
    assert_eq!(
        refused["structuredContent"]["result"]["error"]["code"],
        "verification_page_requires_proof"
    );
    // A newer verification became the batch's current proof: the page's own
    // proof is refused, and still on disk as it was (#911).
    let newer = [persisted.as_slice(), b" "].concat();
    server.save_current_proof(&batch_id, &newer);
    let refused = server
        .call_tool_response("verify_import", next.clone())
        .await
        .value;
    assert_eq!(
        refused["structuredContent"]["result"]["error"]["code"],
        "verification_proof_changed"
    );
    assert_eq!(fs::read(&proof_path).unwrap(), persisted);
    // The current proof's bytes no longer match the digest the journal records.
    fs::write(&server.current_proof_paths(&batch_id)[0], b"{}").unwrap();
    let mut altered = next;
    altered["proof_sha256"] = json!(crate::agent::sha256_hex(&newer));
    let refused = server
        .call_tool_response("verify_import", altered)
        .await
        .value;
    assert_eq!(
        refused["structuredContent"]["result"]["error"]["code"],
        "verification_proof_altered"
    );
}

/// Every page of a dispatched batch's verification states the same outcome,
/// from its proof: a later page reads no Tally and says what the first said.
#[tokio::test]
async fn a_later_page_of_a_dispatched_batch_states_the_headline_of_the_first() {
    let simulator = SequenceSimulator::spawn(qualified_import_cycle_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let built = server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("input"))
        .await
        .expect("build");
    let batch_id = built.payload["result"]["batch_id"]
        .as_str()
        .expect("batch id")
        .to_string();
    let saved = server
        .latest_import_snapshot(&batch_id)
        .expect("saved snapshot")
        .expect("batch");
    {
        let _admission = server.lock_import_admission().expect("admission lock");
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&saved.batch))
            .expect("dispatch intent");
    }
    let args = json!({"company_guid": CAPTURED_GUID, "batch_id": batch_id});
    let first = server
        .call_tool_response("verify_import", args.clone())
        .await
        .value;
    let page = &first["structuredContent"]["result"];
    let [proof_path, _] = server.current_proof_paths(&batch_id);
    let proof: Value = serde_json::from_slice(&fs::read(proof_path).unwrap()).unwrap();
    let rows = proof["vouchers"].as_array().unwrap();
    let verified = rows
        .iter()
        .filter(|row| row["status"] == "posted_verified")
        .count();
    let headline = &first["structuredContent"]["headline"];
    assert_eq!(headline["batch"]["vouchers"], rows.len(), "{first}");
    assert_eq!(headline["batch"]["confirmed"], verified, "{first}");
    assert_eq!(
        headline["batch"]["verdict"], proof["verification_status"],
        "{first}"
    );
    assert!(headline["lead"].is_string(), "{first}");
    let mut next = args;
    next["proof_sha256"] = page["proof"]["sha256"].clone();
    next["offset"] = json!(verified);
    let later = server.call_tool_response("verify_import", next).await.value;
    // The batch is unreconciled, so the page is an error, as the first was;
    // its headline is still the same.
    assert_eq!(later["isError"], first["isError"], "{later}");
    assert_eq!(later["structuredContent"]["headline"], *headline, "{later}");
}

/// The lead promises a next step only where a row has one: of the ten statuses
/// a voucher can be left in, four carry a next step and six do not, and the
/// lead is the same for both. Each status is counted in its own field, a
/// result that sent nothing has no headline, and a result with no row has none.
#[test]
fn the_batch_lead_claims_a_next_step_only_where_a_row_has_one() {
    let result = |state: Value, statuses: &[&str]| {
        json!({
            "dispatch": {"state": state},
            "verification_status": "verification_incomplete",
            "vouchers": statuses
                .iter()
                .map(|status| json!({"status": status}))
                .collect::<Vec<_>>(),
        })
    };
    let with_next_step = [
        "bound_not_in_window",
        "book_rolled_back",
        "sent_not_attributed",
        "tally_reported_not_created",
    ];
    let without_next_step = [
        "matching_content_observed",
        "posted_divergent",
        "posted_not_effective",
        "not_found",
        "not_attributable",
        "duplicate_fingerprint",
    ];
    // Every status the headline counts is in one of the two lists: a status
    // added to the counter must be sorted here before this test passes.
    let counted = serde_json::to_value(super::super::headline::NotConfirmed::default()).unwrap();
    let mut counted = counted
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .filter(|status| *status != "unrecognised")
        .collect::<Vec<_>>();
    let mut listed = with_next_step
        .into_iter()
        .chain(without_next_step)
        .collect::<Vec<_>>();
    counted.sort_unstable();
    listed.sort_unstable();
    assert_eq!(counted, listed);
    for status in with_next_step {
        assert!(verification::plain_next_step(status).is_some(), "{status}");
    }
    for status in without_next_step {
        assert_eq!(verification::plain_next_step(status), None, "{status}");
    }
    for status in with_next_step.into_iter().chain(without_next_step) {
        let headline =
            verification::batch_headline(&result(json!("reconciliation_required"), &[status]))
                .map(|headline| serde_json::to_value(headline).unwrap())
                .expect("a dispatched batch states how it ended");
        assert_eq!(
            headline["lead"],
            "The voucher of this batch is not confirmed in Tally: check it in Tally before doing anything else with it; its row says what was found, and gives a next step where there is one. ComplyEaze Bridge will not send this saved batch again.",
            "{status}"
        );
        // Only the status's own count is one: no other field takes it.
        assert_eq!(headline["batch"]["not_confirmed"][status], 1, "{status}");
        let others = headline["batch"]["not_confirmed"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(name, _)| name.as_str() != status)
            .map(|(_, count)| count.as_u64().unwrap())
            .sum::<u64>();
        assert_eq!(others, 0, "{status}");
    }
    // A result that sent nothing, or lists no voucher, states no outcome.
    assert!(
        verification::batch_headline(&result(json!("not_dispatched"), &["not_found"])).is_none()
    );
    assert!(verification::batch_headline(&json!({
        "vouchers": [{"status": "not_found"}],
    }))
    .is_none());
    assert!(verification::batch_headline(&result(json!("posted_verified"), &[])).is_none());
}

async fn verify_saved_batch_after_dispatch(
    dispatched: bool,
    dispatch_response: Option<ledger::DispatchResponse>,
    max_bytes: usize,
) -> (ToolResponse, ledger::BatchSnapshot, String) {
    let simulator = SequenceSimulator::spawn(qualified_import_cycle_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let built = server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("input"))
        .await
        .expect("build");
    let batch_id = built.payload["result"]["batch_id"]
        .as_str()
        .expect("batch id")
        .to_string();
    let saved = server
        .latest_import_snapshot(&batch_id)
        .expect("saved snapshot")
        .expect("batch");
    if dispatched {
        let admission = server.lock_import_admission().expect("admission lock");
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&saved.batch))
            .expect("dispatch intent");
        if let Some(response) = dispatch_response {
            server
                .append_import_record_while_admitted(&ledger::StatusRecord::response(
                    &saved.batch,
                    response,
                ))
                .expect("dispatch response");
        }
        drop(admission);
    }
    let response = server
        .call_tool_response(
            "verify_import",
            json!({"company_guid":CAPTURED_GUID,"batch_id":batch_id}),
        )
        .await;
    let snapshot = server
        .latest_import_snapshot(&batch_id)
        .expect("persisted snapshot")
        .expect("batch");
    // Six more than before the pre-flight bound: verify_import's high-water read.
    assert_eq!(
        simulator.finish().expect("captured plan requests").len(),
        56 + BUILD_NUMBERING_PLANS
    );
    let markdown = fs::read_to_string(&server.current_proof_paths(&batch_id)[1]).unwrap();
    (response, snapshot, markdown)
}

#[tokio::test]
async fn dispatched_verification_persists_reconciliation_for_missing_or_dirty_response() {
    for response in [None, Some(persisted_dispatch_response(0, 1))] {
        let (outcome, snapshot, markdown) =
            verify_saved_batch_after_dispatch(true, response, 200_000).await;
        assert_eq!(outcome.value["isError"], true);
        assert_eq!(
            outcome.value["structuredContent"]["result"]["dispatch"]["state"],
            "reconciliation_required"
        );
        assert_eq!(snapshot.batch.status, "verification_incomplete");
        assert!(markdown.contains("Dispatch verdict: `reconciliation_required`"));
        assert!(markdown.contains("this report does not confirm posting"));
        assert!(markdown.contains("Error: `import_reconciliation_required`"));
    }
}

#[tokio::test]
async fn response_missing_step_is_omitted_when_it_would_exceed_the_page_budget() {
    // A budget the whole answer fits without the step, and its never-cut parts
    // do not fit with it: the batch keeps its own code (#2556). The exact
    // boundary is pinned in post's tests; here the answer's own cap would
    // withhold the whole response first.
    let (outcome, _, _) = verify_saved_batch_after_dispatch(true, None, 200_000).await;
    let mut with_step = outcome.value["structuredContent"]["result"].clone();
    with_step["items"] = json!([]);
    let _ = super::super::drop_tally_line_error_text(&mut with_step);
    let mut without_step = with_step.clone();
    without_step["error"]
        .as_object_mut()
        .expect("reconciliation error")
        .remove("next_step");
    let max_bytes = without_step.to_string().len();
    assert!(with_step.to_string().len() > max_bytes);

    let (outcome, _, _) = verify_saved_batch_after_dispatch(true, None, max_bytes).await;
    let error = &outcome.value["structuredContent"]["error"];
    assert_eq!(
        error["code"], "import_reconciliation_required",
        "{}",
        outcome.value
    );
    assert!(error.get("next_step").is_none(), "{}", outcome.value);
}

#[tokio::test]
async fn current_dispatch_persists_its_reconciliation_verdict_before_returning_the_proof() {
    let simulator = SequenceSimulator::spawn(qualified_import_cycle_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let built = server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("input"))
        .await
        .expect("build");
    let batch_id = built.payload["result"]["batch_id"]
        .as_str()
        .expect("batch id")
        .to_string();
    let saved = server
        .latest_import_snapshot(&batch_id)
        .expect("saved snapshot")
        .expect("batch");
    let response = persisted_dispatch_response(1, 0);
    let admission = server.lock_import_admission().expect("admission lock");
    server
        .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&saved.batch))
        .expect("dispatch intent");
    server
        .append_import_record_while_admitted(&ledger::StatusRecord::response(
            &saved.batch,
            response,
        ))
        .expect("dispatch response");
    drop(admission);

    let outcome = server
        .verify_import_after_current_dispatch(
            &json!({"company_guid":CAPTURED_GUID,"batch_id":batch_id}),
            json!({"state":"not_checked","reason":"masters_unmoved"}),
            None,
        )
        .await
        .expect("current dispatch verification");
    let persisted: Value = serde_json::from_slice(
        &std::fs::read(&server.current_proof_paths(&batch_id)[0]).expect("persisted proof"),
    )
    .expect("proof JSON");
    let latest = server
        .latest_import_snapshot(&batch_id)
        .expect("latest snapshot")
        .expect("batch");
    assert_eq!(
        outcome.payload["result"]["dispatch"]["state"],
        "reconciliation_required"
    );
    assert_eq!(persisted["dispatch"], outcome.payload["result"]["dispatch"]);
    assert_eq!(persisted["dispatch"]["counters"]["created"], 1);
    assert_eq!(persisted["dispatch"]["automatic_retry"], false);
    assert_eq!(latest.batch.status, "verification_incomplete");
    // Six more than before the pre-flight bound: verify_import's high-water read.
    assert_eq!(
        simulator.finish().expect("captured plan requests").len(),
        56 + BUILD_NUMBERING_PLANS
    );
}

#[test]
fn master_match_byte_cap_retains_narrow_fold_candidate() {
    let suffix = "α".repeat(880);
    let source = format!("αβγδεζ/{suffix}");
    let narrow = format!("αβγδεζ {suffix}");
    let upper = ['Α', 'Β', 'Γ', 'Δ', 'Ε', 'Ζ'];
    let lower = ['α', 'β', 'γ', 'δ', 'ε', 'ζ'];
    let mut names = vec![narrow.clone()];
    for mask in 1..=10 {
        let prefix = upper
            .iter()
            .zip(lower)
            .enumerate()
            .map(|(bit, (u, l))| if mask & (1 << bit) == 0 { *u } else { l })
            .collect::<String>();
        names.push(format!("{prefix}/{suffix}"));
    }
    assert!(names.iter().map(String::len).sum::<usize>() > 8192);
    let borrowed = names.iter().map(String::as_str).collect::<Vec<_>>();
    let rendered = one_master_match(&source, &borrowed);
    let listed = rendered["candidates"].as_array().unwrap();
    assert_eq!(listed[0]["name"][super::super::PARTY_NAME_MARKER], narrow);
    assert!(listed.iter().all(|v| v["rule"] == "normalized_equal"));
    assert_eq!(rendered["candidates_truncated"], true);
}

/// The qualified build-and-verify cycle, except that verify_import's window
/// (planned whole: ten vouchers under the mark) is refused by Tally as too
/// large and read again as its two days, then replayed day by day.
fn verify_split_after_refusal_plans() -> Vec<ScenarioPlan> {
    let cycle = qualified_import_cycle_plans();
    // Legs 0..44, and the numbering read, build the batch and open
    // verify_import through its marks.
    let (company, status, premark) = (
        cycle[44 + BUILD_NUMBERING_PLANS].clone(),
        cycle[46 + BUILD_NUMBERING_PLANS].clone(),
        cycle[39 + BUILD_NUMBERING_PLANS].clone(),
    );
    let readback = cycle[45 + BUILD_NUMBERING_PLANS]
        .fixture
        .body()
        .into_owned();
    let first = readback.find("<VOUCHER ").unwrap();
    let second = readback.rfind("<VOUCHER ").unwrap();
    let end = readback.rfind("</COLLECTION>").unwrap();
    let day = |voucher: &str| {
        let mut plan = cycle[45 + BUILD_NUMBERING_PLANS].clone();
        plan.fixture = Fixture::SyntheticXml(format!(
            "{}{voucher}{}",
            &readback[..first],
            &readback[end..]
        ));
        plan
    };
    let (day_one, day_two) = (day(&readback[first..second]), day(&readback[second..end]));
    let paired = |body: &ScenarioPlan| {
        vec![
            company.clone(),
            body.clone(),
            status.clone(),
            body.clone(),
            status.clone(),
            company.clone(),
        ]
    };
    let mut plans = cycle[..44 + BUILD_NUMBERING_PLANS].to_vec();
    // The whole window, refused as over the transport cap.
    plans.push(company.clone());
    plans.push(cycle[45 + BUILD_NUMBERING_PLANS].clone().with_framing(
        ResponseFraming::DeclaredContentLength {
            bytes: bridge_tally_transport::XML_RESPONSE_MAX_BYTES + 1,
        },
    ));
    for body in [&day_one, &day_two, &premark, &day_one, &day_two, &premark] {
        plans.extend(paired(body));
    }
    plans
}

#[tokio::test]
async fn a_split_verification_replays_with_its_witness_and_refuses_the_whole_pre_post_request() {
    // Review of #520, through the tool:
    // - verify_import's corroboration must replay the split read's parts with
    //   its witness. Without it the replay of a divided read is refused as
    //   unwitnessed, so this verification succeeding is what pins the hand-off.
    // - post_import's verification must refuse, before approval, the whole
    //   window it would send inside the dispatch lease: Tally has just refused
    //   that very request.
    for for_post in [false, true] {
        let simulator =
            SequenceSimulator::spawn(verify_split_after_refusal_plans()).expect("simulator");
        let directory = tempfile::tempdir().expect("temporary data directory");
        let server = Server::new(super::super::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".to_string(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().to_path_buf(),
            max_rows: 10,
            max_bytes: 200_000,
            redaction: super::super::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        let built = server
            .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("json"))
            .await
            .expect("build");
        let args = json!({"company_guid":CAPTURED_GUID,
            "batch_id": built.payload["result"]["batch_id"].as_str().expect("batch id")});
        if for_post {
            let failure = match server.verify_import_for_post(&args).await {
                Err(failure) => failure,
                Ok(_) => panic!("the whole window Tally refused must not be admitted"),
            };
            assert_eq!(failure.code, ImportPostCode::WindowNotBounded.as_str());
            assert!(failure.evidence.is_some());
        } else {
            let proof = server.verify_import(&args).await.expect("verify");
            assert_eq!(
                proof.payload["result"]["counts"]["matching_content_observed"],
                2
            );
        }
        assert_eq!(
            simulator.finish().expect("requests").len(),
            82 + BUILD_NUMBERING_PLANS
        );
    }
}

/// #1241: the same cycle on a book large enough to be counted (a mark of 1,000):
/// verify_import's window is counted by a census of its own, read whole, refused
/// by Tally as too large, and read again as its two days, each admitted against
/// that census; the marks read after the last day equal the ones it opened on.
/// Such a read is not replayed: nothing follows the closing marks.
fn verify_counted_split_plans() -> Vec<ScenarioPlan> {
    let cycle = qualified_import_cycle_plans();
    let (company, status) = (
        cycle[44 + BUILD_NUMBERING_PLANS].clone(),
        cycle[46 + BUILD_NUMBERING_PLANS].clone(),
    );
    let counted = |plan: &ScenarioPlan| {
        let mut plan = plan.clone();
        let body = plan.fixture.body().into_owned();
        assert!(body.contains("<ALTVCHID>10</ALTVCHID>"), "a marks answer");
        plan.fixture = Fixture::SyntheticXml(
            body.replace("<ALTVCHID>10</ALTVCHID>", "<ALTVCHID>1000</ALTVCHID>"),
        );
        plan
    };
    let premark = counted(&cycle[39 + BUILD_NUMBERING_PLANS]);
    let readback = cycle[45 + BUILD_NUMBERING_PLANS]
        .fixture
        .body()
        .into_owned();
    let first = readback.find("<VOUCHER ").unwrap();
    let second = readback.rfind("<VOUCHER ").unwrap();
    let end = readback.rfind("</COLLECTION>").unwrap();
    let day = |voucher: &str| {
        let mut plan = cycle[45 + BUILD_NUMBERING_PLANS].clone();
        plan.fixture = Fixture::SyntheticXml(format!(
            "{}{voucher}{}",
            &readback[..first],
            &readback[end..]
        ));
        plan
    };
    let (day_one, day_two) = (day(&readback[first..second]), day(&readback[second..end]));
    let paired = |body: &ScenarioPlan| {
        vec![
            company.clone(),
            body.clone(),
            status.clone(),
            body.clone(),
            status.clone(),
            company.clone(),
        ]
    };
    let mut plans = cycle[..44 + BUILD_NUMBERING_PLANS].to_vec();
    // verify_import's own marks read: the book is counted from here.
    plans[39 + BUILD_NUMBERING_PLANS] = counted(&cycle[39 + BUILD_NUMBERING_PLANS]);
    plans[41 + BUILD_NUMBERING_PLANS] = counted(&cycle[41 + BUILD_NUMBERING_PLANS]);
    // The census of the window, then the whole window, refused as over the cap.
    plans.extend(paired(&cycle[45 + BUILD_NUMBERING_PLANS]));
    plans.push(company.clone());
    plans.push(cycle[45 + BUILD_NUMBERING_PLANS].clone().with_framing(
        ResponseFraming::DeclaredContentLength {
            bytes: bridge_tally_transport::XML_RESPONSE_MAX_BYTES + 1,
        },
    ));
    for body in [&day_one, &day_two, &premark] {
        plans.extend(paired(body));
    }
    plans
}

#[tokio::test]
async fn a_counted_and_bracketed_verification_is_not_replayed_and_the_proof_says_so() {
    // 44 legs to open verify_import through its marks, the census (6), the
    // whole window Tally refuses (2), the two days and the closing marks (18).
    // A replay would add 18 more, which this plan does not script. (A read
    // that had a part refused is never admitted for a post, as the test above
    // pins, so this runs the verification alone.)
    let simulator = SequenceSimulator::spawn(verify_counted_split_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server = Server::new(super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let built = server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("json"))
        .await
        .expect("build");
    let batch_id = built.payload["result"]["batch_id"]
        .as_str()
        .expect("batch id")
        .to_string();
    let args = json!({"company_guid":CAPTURED_GUID, "batch_id": batch_id});
    let proof = server.verify_import(&args).await.expect("verify");
    assert_eq!(
        proof.payload["result"]["counts"]["matching_content_observed"],
        2
    );
    // The proof the journal names as current (bridge#911), not a fixed name.
    let persisted: Value = serde_json::from_slice(
        &server
            .read_persisted_proof(&batch_id)
            .expect("persisted proof"),
    )
    .expect("proof JSON");
    assert_eq!(
        persisted["evidence"]["voucher_read_corroboration"],
        json!({"state": "not_sent", "reason": "counted_and_bracketed_read"})
    );
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS + 6 + 2 + 18
    );
}

// bridge#626: a ledger whose stored name ends in CR LF. The catalogue carries
// it verbatim; these pin that the build can now name it, by its exact bytes
// only, and write it so an XML reader recovers those bytes.

#[test]
fn a_ledger_name_may_end_in_one_crlf_and_nothing_else() {
    let input = captured_catalogue_payload();
    // Only a single trailing CR LF has been observed to import onto a stored
    // ledger; every other spelling of a line break stays refused.
    for (ledger, admitted) in [
        ("Bridge Nested Debtor WR4\r\n", true),
        ("Bridge Nested Debtor WR4\n", false),
        ("Bridge Nested Debtor WR4\r", false),
        ("Bridge Nested Debtor WR4\r\n\r\n", false),
        ("Bridge\r\nNested Debtor WR4", false),
        ("Bridge Nested Debtor WR4\t", false),
        ("Bridge Nested Debtor WR4\u{1}\r\n", false),
        ("\r\n", false),
    ] {
        let mut changed = input.clone();
        changed.vouchers[0].entries[0].ledger = ledger.to_string();
        assert_eq!(payload_verdict(&changed).is_ok(), admitted, "{ledger:?}");
    }
}

fn requested_match(wanted: &str, catalogue: &[&str]) -> Value {
    let catalogue = catalogue
        .iter()
        .map(|name| name.to_string())
        .collect::<Vec<_>>();
    let mut report = requested_master_report(
        &requested_masters(&[wanted.to_string()]).expect("admitted name"),
        &catalogue,
    )
    .expect("report");
    assert_eq!(report.len(), 1);
    report.remove(0)
}

#[test]
fn a_name_ending_in_a_line_break_binds_only_to_those_exact_bytes() {
    let exact = requested_match("ACME\r\n", &["ACME\r\n", "ACME"]);
    assert_eq!(exact["match_state"], "exact");
    assert_eq!(exact["importable"], true);
    assert_eq!(
        exact["exact_live_spelling"][super::super::PARTY_NAME_MARKER].as_str(),
        Some("ACME\r\n")
    );
    // A different trailing run is a different name: no fold may select it,
    // and no candidate is offered, since the fold that finds one finds its twin.
    for catalogue in [&["ACME\n"][..], &["ACME"][..]] {
        let missing = requested_match("ACME\r\n", catalogue);
        assert_eq!(missing["match_state"], "missing", "{catalogue:?}");
        assert_eq!(missing["candidates"], json!([]));
        assert_eq!(missing["reason"], "master_binding_no_candidate");
    }
    // The plain name is unchanged: it still reaches a CR LF ledger only as a
    // near miss, for an operator to select.
    assert_eq!(
        one_master_match("ACME", &["ACME\r\n"])["match_state"],
        "near_miss"
    );
}

#[test]
fn a_requested_report_keeps_the_order_names_were_requested_in() {
    let catalogue = ["Alpha", "Beta\r\n", "Gamma"].map(str::to_string);
    let requested = ["Alpha", "Beta\r\n", "Gamma"].map(str::to_string);
    let report =
        requested_master_report(&requested_masters(&requested).unwrap(), &catalogue).unwrap();
    let names = report
        .iter()
        .map(|master| {
            master["requested"][super::super::PARTY_NAME_MARKER]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect::<Vec<_>>();
    assert_eq!(names, requested);
    assert!(report.iter().all(|master| master["match_state"] == "exact"));
}

#[test]
fn only_one_trailing_crlf_makes_a_live_spelling_importable() {
    assert!(live_spelling_importable(0, "ACME\r\n"));
    assert!(live_spelling_importable(0, "ACME"));
    assert!(!live_spelling_importable(0, "ACME\n"));
    assert!(!live_spelling_importable(0, "ACME\r\n\r\n"));
    assert!(!live_spelling_importable(0, "ACME\r\nSecond Line"));
    assert!(!live_spelling_importable(0, "ACME\t"));
    assert!(!live_spelling_importable(0, "\r\n"));
}

#[test]
fn a_ledger_line_break_is_written_as_character_references() {
    let mut input = admitted_captured_payload();
    input.vouchers[0].entries[0].ledger = "Bridge Nested Debtor WR4\r\n".to_string();
    let xml = render_import_xml(
        &crate::synthetic_company_name("Company"),
        &input.vouchers,
        "bridge-batch",
    );
    assert!(
        !xml.contains("WR4\r") && !xml.contains("WR4\n"),
        "never raw"
    );
    let written = xml
        .split("<LEDGERNAME>")
        .nth(1)
        .and_then(|rest| rest.split("</LEDGERNAME>").next())
        .unwrap();
    assert_eq!(written, "Bridge Nested Debtor WR4&#13;&#10;");
    assert_eq!(
        quick_xml::escape::unescape(written).unwrap(),
        "Bridge Nested Debtor WR4\r\n",
        "an XML reader recovers the stored bytes"
    );
}

#[test]
fn a_name_folding_equal_to_two_live_ledgers_is_reported_whichever_it_names() {
    let catalogue = [
        ("ACME\r\n", Some("Sundry Creditors")),
        ("ACME", Some("Sundry Debtors")),
        ("Other", Some("Sundry Debtors")),
        ("ACME Traders", Some("Sundry Debtors")),
        ("Acme-Co", Some("Sundry Creditors")),
        ("ACME CO", Some("Sundry Debtors")),
        ("Rent/Office", Some("Indirect Expenses")),
        ("Rent Office", Some("Indirect Expenses")),
    ];
    let family = |names: &[(&str, &str)]| {
        names
            .iter()
            .map(|(name, parent)| (name.to_string(), Some(parent.to_string())))
            .collect::<Vec<_>>()
    };
    // Both directions of the trailing line break, a case-and-dash pair, and the
    // gateway fold Tally was measured to apply, a slash as a space (§9.4d).
    for (requested, live) in [
        (
            "ACME",
            family(&[("ACME\r\n", "Sundry Creditors"), ("ACME", "Sundry Debtors")]),
        ),
        (
            "ACME\r\n",
            family(&[("ACME\r\n", "Sundry Creditors"), ("ACME", "Sundry Debtors")]),
        ),
        (
            "ACME CO",
            family(&[
                ("Acme-Co", "Sundry Creditors"),
                ("ACME CO", "Sundry Debtors"),
            ]),
        ),
        (
            "Rent/Office",
            family(&[
                ("Rent/Office", "Indirect Expenses"),
                ("Rent Office", "Indirect Expenses"),
            ]),
        ),
    ] {
        assert_eq!(
            folded_twins(
                &[requested.to_string()],
                catalogue.iter().copied(),
                std::iter::empty()
            ),
            [FoldedTwins {
                requested: requested.to_string(),
                live,
                through_alias: Default::default(),
                has_alias: false,
            }],
            "{requested:?}"
        );
    }
    for alone in ["Other", "ACME Traders"] {
        assert!(
            folded_twins(
                &[alone.to_string()],
                catalogue.iter().copied(),
                std::iter::empty()
            )
            .is_empty(),
            "{alone}"
        );
    }
}

#[test]
fn a_folded_twin_marks_the_report_unimportable_with_its_own_remedy() {
    let names = ["ACME\r\n".to_string(), "Other".to_string()];
    let catalogue = ["ACME\r\n", "ACME", "Other"].map(str::to_string);
    let mut report =
        requested_master_report(&requested_masters(&names).unwrap(), &catalogue).unwrap();
    assert_eq!(report[0]["importable"], true, "exact before the twin check");
    annotate_folded_twins(
        &mut report,
        &names,
        [
            ("ACME\r\n", Some("Sundry Creditors")),
            ("ACME", None),
            ("Other", None),
        ]
        .into_iter(),
        std::iter::empty(),
    );
    assert_eq!(report[0]["importable"], false);
    assert_eq!(report[0]["folded_twins"][0]["parent"], "Sundry Creditors");
    assert_eq!(
        report[0]["folded_twins"][1]["name"][super::super::PARTY_NAME_MARKER].as_str(),
        Some("ACME")
    );
    assert!(report[1].get("folded_twins").is_none());
    assert_eq!(report[1]["importable"], true);
    let guidance = master_recovery_guidance(&report);
    assert!(guidance.contains("folded_twins"), "{guidance}");
    assert!(
        !guidance.contains("character imports do not accept"),
        "a twin is not a spelling problem: {guidance}"
    );
}

#[test]
fn a_twin_needing_both_folds_is_still_found() {
    // Neither fold alone joins these: one needs the slash step and the other
    // the line break or a non-ASCII case. The composite key does.
    for (requested, other) in [("Rent/Office\r\n", "RENT OFFICE"), ("Café/Bar", "CAFÉ BAR")] {
        let catalogue = [(requested, None), (other, None)];
        let twins = folded_twins(
            &[requested.to_string()],
            catalogue.iter().copied(),
            std::iter::empty(),
        );
        assert_eq!(twins.len(), 1, "{requested:?}");
        assert_eq!(twins[0].live.len(), 2, "{requested:?}");
    }
}

/// #626: a pair is admitted only when it is two ledgers differing by exactly a
/// trailing CR LF, the name equals one of them byte for byte, the batch does not
/// name the other, no alias folds equal, and both groups were read.
#[test]
fn only_one_exact_name_with_one_line_break_twin_is_a_line_break_pair() {
    fn pair(
        requested: &str,
        batch: &[&str],
        catalogue: &[(&str, Option<&str>)],
        aliases: &[(&str, &str)],
    ) -> Option<LineBreakTwin> {
        let batch = batch.iter().map(ToString::to_string).collect::<Vec<_>>();
        let twins = folded_twins(
            &[requested.to_string()],
            catalogue.iter().copied(),
            aliases.iter().copied(),
        );
        let found = twins.first().expect("a family");
        let admitted = found.line_break_twin(&batch);
        assert_eq!(
            refused_twins(twins.clone(), &batch).is_empty(),
            admitted.is_some()
        );
        admitted
    }
    let plain = ("Cash", Some("Cash-in-Hand"));
    let broken = ("Cash\r\n", Some("Bank Accounts"));
    for catalogue in [[plain, broken], [broken, plain]] {
        assert_eq!(
            pair("Cash", &["Cash"], &catalogue, &[]),
            Some(LineBreakTwin {
                named: "Cash".into(),
                named_group: "Cash-in-Hand".into(),
                other: "Cash\r\n".into(),
                other_group: "Bank Accounts".into(),
            })
        );
        assert_eq!(
            pair("Cash\r\n", &["Cash\r\n"], &catalogue, &[]),
            Some(LineBreakTwin {
                named: "Cash\r\n".into(),
                named_group: "Bank Accounts".into(),
                other: "Cash".into(),
                other_group: "Cash-in-Hand".into(),
            })
        );
    }
    type Row<'a> = (
        &'a str,
        &'a [&'a str],
        &'a [(&'a str, Option<&'a str>)],
        &'a [(&'a str, &'a str)],
    );
    let refused: [Row; 8] = [
        // Equal to neither ledger: only a fold reaches them.
        ("CASH", &["CASH"], &[plain, broken], &[]),
        // The batch names both, so no line can say which one it uses.
        ("Cash", &["Cash", "Cash\r\n"], &[plain, broken], &[]),
        // A third ledger in the family.
        ("Cash", &["Cash"], &[plain, broken, ("CASH", None)], &[]),
        // The two differ by more than the line break.
        (
            "Cash",
            &["Cash"],
            &[plain, ("cash\r\n", Some("Bank Accounts"))],
            &[],
        ),
        // Neither is a plain name, so "no line break" would be false of both.
        (
            "Cash\r\n",
            &["Cash\r\n"],
            &[broken, ("Cash\r\n\r\n", Some("Bank Accounts"))],
            &[],
        ),
        // An alias of a member, and a ledger in the family through an alias.
        ("Cash", &["Cash"], &[plain, broken], &[("Cash", "CASH")]),
        (
            "Cash",
            &["Cash"],
            &[plain, ("Other", Some("Bank Accounts"))],
            &[("Other", "Cash\r\n")],
        ),
        // A group that was not read cannot be shown.
        ("Cash", &["Cash"], &[plain, ("Cash\r\n", None)], &[]),
    ];
    for (requested, batch, catalogue, aliases) in refused {
        assert_eq!(
            pair(requested, batch, catalogue, aliases),
            None,
            "{requested:?} {batch:?} {catalogue:?} {aliases:?}"
        );
    }
}

// ---- Aliases (#1688) ------------------------------------------------------------------------------
//
// No alias twin can be made on Tally's screen (it refuses an alias equal to another ledger's name), so these
// states are constructed: tuples for the twin check, and the committed shape-lab ledger capture with a row's
// language list edited for the report. None of it is a capture.

fn twins_with_aliases(
    requested: &str,
    catalogue: &[(&str, Option<&str>)],
    aliases: &[(&str, &str)],
) -> Vec<FoldedTwins> {
    folded_twins(
        &[requested.to_string()],
        catalogue.iter().copied(),
        aliases.iter().copied(),
    )
}

#[test]
fn an_alias_that_folds_equal_to_another_ledger_makes_the_two_a_twin() {
    let catalogue = [("ACME", Some("Sundry Debtors")), ("Other", None)];
    for requested in ["ACME", "acme", "Acme Co"] {
        let aliases: &[(&str, &str)] = if requested == "Acme Co" {
            &[("ACME", "Acme-Co"), ("Other", "ACME CO")]
        } else {
            &[("Other", "Acme")]
        };
        let found = twins_with_aliases(requested, &catalogue, aliases);
        if requested == "Acme Co" {
            // Two aliases, no ledger named like the request: still two ledgers.
            assert_eq!(found.len(), 1, "{requested}");
            assert_eq!(found[0].live.len(), 2, "{requested}");
            assert_eq!(found[0].through_alias.len(), 2, "{requested}");
        } else {
            assert_eq!(found.len(), 1, "{requested}");
            assert_eq!(
                found[0].live,
                [
                    ("ACME".to_string(), Some("Sundry Debtors".to_string())),
                    ("Other".to_string(), None)
                ],
                "{requested}"
            );
            assert_eq!(
                found[0].through_alias,
                BTreeMap::from([("Other".to_string(), "Acme".to_string())]),
                "only the ledger reached through its alias says so: {requested}"
            );
        }
    }
}

#[test]
fn an_alias_that_folds_equal_to_its_own_ledger_is_one_ledger_not_a_twin() {
    let catalogue = [("ACME", None), ("Other", None)];
    assert!(twins_with_aliases("ACME", &catalogue, &[("ACME", "acme")]).is_empty());
    assert!(twins_with_aliases("acme", &catalogue, &[("ACME", "Acme")]).is_empty());
}

#[test]
fn a_name_that_is_only_one_ledgers_alias_is_no_twin() {
    let catalogue = [("ACME", None), ("Other", None)];
    assert!(twins_with_aliases("Acme Trading", &catalogue, &[("ACME", "Acme Trading")]).is_empty());
}

#[test]
fn an_alias_shared_by_two_ledgers_makes_them_a_twin() {
    let catalogue = [("ACME", None), ("Other", None)];
    let found = twins_with_aliases(
        "Shared",
        &catalogue,
        &[("ACME", "Shared"), ("Other", "SHARED")],
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].live.len(), 2);
    assert_eq!(found[0].through_alias.len(), 2);
}

#[test]
fn a_twin_found_through_an_alias_is_reported_with_that_alias_and_still_unimportable() {
    let names = ["ACME".to_string()];
    let catalogue = ["ACME", "Other"].map(str::to_string);
    let mut report =
        requested_master_report(&requested_masters(&names).unwrap(), &catalogue).unwrap();
    annotate_folded_twins(
        &mut report,
        &names,
        [("ACME", None), ("Other", None)].into_iter(),
        [("Other", "acme")].into_iter(),
    );
    assert_eq!(report[0]["importable"], false);
    let twins = report[0]["folded_twins"].as_array().unwrap();
    assert!(twins[0].get("through_alias").is_none());
    assert_eq!(
        twins[1]["through_alias"][super::super::PARTY_NAME_MARKER].as_str(),
        Some("acme")
    );
    let guidance = master_recovery_guidance(&report);
    assert!(guidance.contains("through_alias"), "{guidance}");
}

const SHAPE_LAB_COMPANY: &str = "BRIDGE SHAPE LAB";
const SHAPE_LAB_GUID: &str = "3a6bd6e1-b835-4bff-89dd-8a6af138c346";

/// The shape-lab ledger capture with the language list of the named rows
/// replaced by `NAME`s: the first the row's own name, then the aliases.
fn shape_lab_catalogue_with_aliases(
    aliased: &[(&str, &[&str])],
) -> bridge_tally_protocol::StandardLedgerCatalog {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-shape-lab-ledger-catalogue.utf16le.xml"
    );
    let mut xml = bridge_tally_protocol::decode_tally_xml_response_bytes_limited(
        bytes,
        "text/xml; charset=utf-16",
        bridge_tally_protocol::ExpectedTallyTextEncoding::Utf16Le,
        bytes.len(),
    )
    .expect("captured response decodes")
    .text;
    for (row, aliases) in aliased {
        let start = xml
            .find(&format!("<LEDGER NAME=\"{row}\""))
            .expect("the capture holds the row");
        let from = start + xml[start..].find("<LANGUAGENAME.LIST>").expect("a list");
        let to = start + xml[start..].find("</LEDGER>").expect("a row end");
        let names = std::iter::once(row)
            .chain(aliases.iter())
            .map(|name| format!("<NAME>{name}</NAME>"))
            .collect::<String>();
        let list = format!(
            "<LANGUAGENAME.LIST><NAME.LIST TYPE=\"String\">{names}</NAME.LIST><LANGUAGEID>0</LANGUAGEID></LANGUAGENAME.LIST>"
        );
        xml = format!("{}{list}{}", &xml[..from], &xml[to..]);
    }
    bridge_tally_protocol::parse_standard_ledger_catalog_with_identities(
        &xml,
        SHAPE_LAB_COMPANY,
        SHAPE_LAB_GUID,
    )
    .expect("the edited capture parses")
}

fn alias_report(
    requested: &[&str],
    catalogue: &bridge_tally_protocol::StandardLedgerCatalog,
) -> Vec<Value> {
    let names = requested
        .iter()
        .map(|name| name.to_string())
        .collect::<Vec<_>>();
    let live = catalogue.names().map(str::to_string).collect::<Vec<_>>();
    let mut report = masters_for_names(&names, &live).unwrap();
    annotate_folded_twins(
        &mut report,
        &names,
        catalogue.parents(),
        catalogue.aliases(),
    );
    annotate_alias_of(&mut report, &names, catalogue);
    report
}

fn alias_of(entry: &Value) -> Option<&str> {
    entry["alias_of"][super::super::PARTY_NAME_MARKER].as_str()
}

#[test]
fn a_name_that_is_one_ledgers_alias_says_which_ledger_and_is_still_not_exact() {
    let catalogue = shape_lab_catalogue_with_aliases(&[("Cash", &["Till Cash"])]);
    let report = alias_report(&["Till Cash", "Cash", "No Such Ledger"], &catalogue);
    assert_eq!(alias_of(&report[0]), Some("Cash"));
    assert_ne!(report[0]["match_state"], "exact", "an alias is never sent");
    assert!(report[0].get("importable").is_none());
    assert!(
        alias_of(&report[1]).is_none(),
        "the ledger's own spelling is exact"
    );
    assert_eq!(report[1]["match_state"], "exact");
    assert!(alias_of(&report[2]).is_none());
    let guidance = master_recovery_guidance(&report);
    assert!(guidance.contains("alias_of"), "{guidance}");
}

#[test]
fn alias_of_is_by_exact_bytes_never_by_a_fold() {
    let catalogue = shape_lab_catalogue_with_aliases(&[("Cash", &["Till Cash"])]);
    for near in ["till cash", "Till  Cash", "Till Cash\r\n"] {
        let report = alias_report(&[near], &catalogue);
        assert!(alias_of(&report[0]).is_none(), "{near:?}");
    }
}

#[test]
fn a_name_that_is_an_alias_of_two_ledgers_names_neither() {
    let names = shape_lab_catalogue_with_aliases(&[])
        .names()
        .filter(|name| *name != "ROUND OFF")
        .take(2)
        .map(str::to_string)
        .collect::<Vec<_>>();
    let catalogue = shape_lab_catalogue_with_aliases(&[
        (names[0].as_str(), &["Shared Alias"]),
        (names[1].as_str(), &["Shared Alias"]),
    ]);
    let report = alias_report(&["Shared Alias"], &catalogue);
    assert!(alias_of(&report[0]).is_none());
    assert!(
        report[0].get("folded_twins").is_some(),
        "two ledgers answer to it: a twin"
    );
}

#[test]
fn a_twin_report_is_not_given_an_alias_of() {
    // The requested name is byte-equal to the alias and folds equal to another
    // ledger's own name ("ROUND OFF"): it is a twin, and a twin is never
    // given an `alias_of` (which ledger it reaches is not established).
    let catalogue = shape_lab_catalogue_with_aliases(&[("Cash", &["Round Off"])]);
    let report = alias_report(&["Round Off"], &catalogue);
    assert!(report[0].get("folded_twins").is_some());
    assert!(alias_of(&report[0]).is_none());
}

#[test]
fn an_alias_entry_gets_its_own_remedy_and_not_the_create_or_select_lines() {
    let catalogue = shape_lab_catalogue_with_aliases(&[("Cash", &["Till Cash"])]);
    let report = alias_report(&["Till Cash"], &catalogue);
    let guidance = master_recovery_guidance(&report);
    assert!(
        guidance.contains("is an alias of a live ledger"),
        "{guidance}"
    );
    assert!(
        !guidance.contains("create the legitimate ledger"),
        "{guidance}"
    );
    assert!(!guidance.contains("explicitly select"), "{guidance}");
    // Another missing name still gets the lines an alias entry must not.
    let report = alias_report(&["Till Cash", "No Such Ledger"], &catalogue);
    assert!(master_recovery_guidance(&report).contains("create the legitimate ledger"));
}

/// The decoded, unescaped text of the first element named `tag` in `xml`.
/// Panics if `xml` does not parse as well-formed XML, or has no such element.
fn decoded_element_text(xml: &str, tag: &str) -> String {
    let mut reader = quick_xml::Reader::from_str(xml);
    loop {
        match reader
            .read_event()
            .expect("request must be well-formed XML")
        {
            quick_xml::events::Event::Start(event) if event.name().as_ref() == tag => {
                let raw = reader
                    .read_text(event.name())
                    .unwrap_or_else(|_| panic!("<{tag}> must have a matching close tag"));
                return quick_xml::escape::unescape(&raw)
                    .expect("text must unescape")
                    .into_owned();
            }
            quick_xml::events::Event::Eof => panic!("no <{tag}> element in:\n{xml}"),
            _ => {}
        }
    }
}

/// The shipped voucher-import write path (`render_voucher_xml` via
/// `render_import_xml`, which also renders the enclosing envelope with
/// `render_import_envelope`): a narration, reference and ledger name
/// carrying every reserved XML character, and a ledger name ending in one CR
/// LF (the one control text a ledger name may carry, bridge#626), each parse
/// back out of the rendered request exactly as supplied (bridge#832).
#[test]
fn shipped_write_path_round_trips_reserved_characters_and_a_ledger_crlf() {
    let narration = "Paid & <vendor> \"X\" 'Y'";
    let reference = "REF & <NO> \"1\" 'A'";
    let ledger = "Bridge & <Ledger> \"Q\" 'A'\r\n";
    let input: ImportPayload<String> = serde_json::from_value(json!({
        "company_guid": GUID,
        "vouchers": [{
            "bridge_txn_id": "txn-escape",
            "date": "2026-09-01",
            "voucher_type": "Journal",
            "narration": narration,
            "reference": reference,
            "entries": [
                {"ledger": ledger, "amount": "12.50", "side": "Dr"},
                {"ledger": "Bridge Offset", "amount": "12.50", "side": "Cr"},
            ],
        }]
    }))
    .expect("synthetic escaping payload");
    payload_verdict(&input).expect("reserved characters and a trailing ledger CR LF are valid");

    let company = "BRIDGE & <SYNTHETIC> \"BOOK\" 'X'";
    let xml = render_import_xml(
        &crate::synthetic_company_name(company),
        &saved(&input).vouchers,
        "batch-escape",
    );

    // The whole rendered request must be well-formed XML: an escaping bug can
    // make it exactly not that.
    let mut reader = quick_xml::Reader::from_str(&xml);
    while reader
        .read_event()
        .expect("import request must be well-formed XML")
        != quick_xml::events::Event::Eof
    {}

    let attribution = import_identity("batch-escape", "txn-escape");
    assert_eq!(
        decoded_element_text(&xml, "NARRATION"),
        format!("{narration} [BRIDGE:{attribution}]")
    );
    assert_eq!(decoded_element_text(&xml, "REFERENCE"), reference);
    assert_eq!(decoded_element_text(&xml, "LEDGERNAME"), ledger);
    // A conforming XML parser folds a literal CR LF (and a lone CR) to LF
    // before the application sees the text (XML 1.0, end-of-line handling);
    // character references are not folded. The text quick_xml hands over skips
    // that step, so apply it here: only an escaped CR LF survives it (bridge#626).
    let folded = xml.replace("\r\n", "\n").replace('\r', "\n");
    assert_eq!(decoded_element_text(&folded, "LEDGERNAME"), ledger);
    assert!(!xml.contains('\r'), "no literal CR may reach the request");
    assert_eq!(decoded_element_text(&xml, "SVCURRENTCOMPANY"), company);
}

/// The bank shapes name their counterparty in PARTYLEDGERNAME, written by the
/// same escaper; a party ledger carrying reserved characters and a trailing
/// CR LF must come back exactly, even after XML's end-of-line folding.
#[test]
fn shipped_write_path_round_trips_a_party_ledger_crlf() {
    let party = "Vendor & <Party> \"Q\" 'A'\r\n";
    let input: ImportPayload<String> = serde_json::from_value(json!({
        "company_guid": GUID,
        "vouchers": [{
            "bridge_txn_id": "txn-party-escape",
            "date": "2026-09-01",
            "voucher_type": "Payment",
            "narration": "Paid",
            "entries": [
                {"ledger": party, "amount": "12.50", "side": "Dr"},
                {"ledger": "Bank", "amount": "12.50", "side": "Cr"},
            ],
        }]
    }))
    .expect("synthetic party escaping payload");
    payload_verdict(&input).expect("a party ledger with reserved characters and CR LF is valid");

    let xml = render_import_xml(
        &crate::synthetic_company_name("BRIDGE SYNTHETIC BOOK"),
        &saved(&input).vouchers,
        "batch-party-escape",
    );
    assert_eq!(decoded_element_text(&xml, "PARTYLEDGERNAME"), party);
    let folded = xml.replace("\r\n", "\n").replace('\r', "\n");
    assert_eq!(decoded_element_text(&folded, "PARTYLEDGERNAME"), party);
    assert!(!xml.contains('\r'), "no literal CR may reach the request");
}

/// A verification result with a divergent row, from the verifier itself: its
/// entries name "Private Synthetic Party", "Expense" and "Bank".
fn divergent_verification() -> Value {
    let input = admitted_payload();
    let line = ImportLedgerLine {
        binding: LedgerBinding::Unbound,
        cash_in_hand_ledgers: Some(Vec::new()),
        on_account_approved: Some(Vec::new()),
        statement: None,
        withdrawn_skips: None,
        endpoint_origin: None,
        identity_scheme: None,
        amends_batch_id: None,
        batch_id: "synthetic-redaction-batch".into(),
        company_guid: GUID.into(),
        company: None,
        txn_ids: vec!["txn-001".into()],
        date_from: stored_date("20260901"),
        date_to: stored_date("20260901"),
        sha256: "synthetic-hash".into(),
        built_at: now(),
        status: "built".into(),
        pre_import_mark: PreImportMark {
            kind: "company_high_water".into(),
            value: Some(10),
            master_value: Some(10),
        },
        vouchers: vec![input.vouchers[0].clone()],
    };
    let voucher = ReadVoucher {
        remote_id: None,
        guid: Some("synthetic-guid-1".into()),
        master_id: None,
        alter_id: Some(11),
        date: bridge_tally_core::TallyDate::parse("20260901").unwrap(),
        voucher_type: Some("Payment".into()),
        narration: Some("Paid & settled [BRIDGE:txn-001]".into()),
        voucher_number: None,
        cancelled: Some(false),
        optional: Some(false),
        effective_date: None,
        entries: vec![ReadEntry {
            ledger: "Private Synthetic Party".into(),
            amount: "-12.50".into(),
            is_deemed_positive: "Yes".into(),
        }],
    };
    let result = verify_observed_batch(&line, &[voucher]).expect("divergent verification");
    assert_eq!(result["vouchers"][0]["status"], "posted_divergent");
    result
}

/// Every path at which a value holds a party-name mark, with array positions
/// as `*`.
fn marked_paths(value: &Value, path: &str, found: &mut std::collections::BTreeSet<String>) {
    match value {
        Value::Object(fields) if fields.contains_key("$bridge_agent_party_name") => {
            found.insert(path.to_string());
        }
        Value::Object(fields) => {
            for (key, field) in fields {
                marked_paths(field, &format!("{path}/{key}"), found);
            }
        }
        Value::Array(items) => {
            for item in items {
                marked_paths(item, &format!("{path}/*"), found);
            }
        }
        _ => {}
    }
}

/// The one list of name fields covers every name the verifier marks: a result
/// saved with its marks removed (the older plain format) and marked again has the
/// verifier's marks back, and the masters list's too, and no others.
#[test]
fn the_name_field_list_covers_every_name_a_verification_marks() {
    let mut result = divergent_verification();
    result["masters_after_post"] = json!({"state":"posted_under_changed_masters","trigger":"masters_moved","ledgers":["Private Changed Ledger"]});
    // An invoice row with the HSN/SAC evidence of its sales line, made by the
    // read-back's own code from the lab's read-back of BP/26-27/0010, edited
    // in one place (DERIVED, not Tally's bytes; the value is invented): its
    // first sales line names a group source, which no capture fills.
    let readback = String::from_utf16(
        &include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-post-dated-no.utf16le.xml"
        )
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>(),
    )
    .unwrap();
    let group =
        "<HSNLEDGERSOURCE>BRIDGE Svc 998313 5%</HSNLEDGERSOURCE>\r\n      <HSNGROUPSOURCE/>";
    assert_eq!(readback.matches(group).count(), 1);
    let readback = readback.replacen(
        group,
        "<HSNLEDGERSOURCE>BRIDGE Svc 998313 5%</HSNLEDGERSOURCE>\r\n      <HSNGROUPSOURCE>Private Group</HSNGROUPSOURCE>",
        1,
    );
    let invoice: ImportVoucher = serde_json::from_value(json!({
        "bridge_txn_id":"invoice-1","date":"20260801","voucher_type":"Sales",
        "voucher_number":"BP/26-27/0010",
        "invoice":{"voucher_type_name":"BRIDGE Sales","place_of_supply":"Rajasthan",
            "observed":{"voucher_type_guid":"g","party_state":"Rajasthan",
                "party_registration_type":"Unregistered/Consumer","party_bill_wise":false,
                "company_state":"Rajasthan","sales_ledgers":["BRIDGE Svc 998313 5%"],
                "hsn_warnings":[{"code":"hsn_warning_not_six_digits","ledger":"BRIDGE Svc 998313 5%",
                    "level":{"group":"Private Group"},"characters":4}]}},
        "entries":[{"ledger":"BRIDGE Walk-in","amount":"1051.00","side":"Dr"}]
    }))
    .unwrap();
    let lines = super::invoice::sales_line_evidence_of(&invoice, &readback);
    assert_eq!(lines.len(), 1);
    result["vouchers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"bridge_txn_id":"invoice-1","status":"posted_verified"}));
    verification::mark_invoice_readback(&mut result, "invoice-1", &[], &lines);
    result["hsn_warnings"] = json!(super::invoice::hsn_warnings_json(&invoice));
    let mut marked = std::collections::BTreeSet::new();
    marked_paths(&result, "", &mut marked);
    assert!(!marked.is_empty(), "the verifier marks its names");
    let mut saved = super::super::redact_value(result, super::super::Redaction::None);
    let mut plain = std::collections::BTreeSet::new();
    marked_paths(&saved, "", &mut plain);
    assert!(plain.is_empty(), "{saved}");
    mark_verification_names(&mut saved);
    let mut again = std::collections::BTreeSet::new();
    marked_paths(&saved, "", &mut again);
    marked.insert("/masters_after_post/ledgers/*".to_string());
    assert_eq!(again, marked);
    let listed: std::collections::BTreeSet<String> = VERIFICATION_NAME_FIELDS
        .iter()
        .map(|path| format!("/{}", path.join("/")))
        .collect();
    assert_eq!(again, listed, "the list names exactly the marked fields");
}

/// Verification pages apply the configured redaction to ledger names. A saved
/// proof holding a divergent row (made by the verifier and saved as the tool
/// saves it) is served under mask_parties with no ledger name, and under none
/// with the names, so the check is not vacuous.
#[tokio::test]
async fn verification_pages_mask_ledger_names_under_mask_parties() {
    let simulator = SequenceSimulator::spawn(qualified_import_cycle_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("temporary data directory");
    let server_with = |redaction| {
        Server::new(super::super::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().to_path_buf(),
            max_rows: 10,
            max_bytes: 200_000,
            redaction,
            import_enabled: true,
            posting: crate::agent::Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        })
    };
    let masked = server_with(super::super::Redaction::MaskParties);
    let built = masked
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).expect("input"))
        .await
        .expect("build");
    let batch_id = built.payload["result"]["batch_id"]
        .as_str()
        .expect("batch id")
        .to_string();
    let args = json!({"company_guid": CAPTURED_GUID, "batch_id": batch_id});
    let first = masked
        .call_tool_response("verify_import", args.clone())
        .await
        .value;
    assert_ne!(first["isError"], true, "{first}");

    // A divergent row from the verifier and a changed-masters doubt, saved in
    // the older plain format (plain names, and a message listing the ledgers)
    // and in the current, marked one.
    let divergent = divergent_verification();
    let original: Value =
        serde_json::from_slice(&fs::read(&masked.current_proof_paths(&batch_id)[0]).unwrap())
            .unwrap();
    let names = ["Private Synthetic Party", "Private Changed Ledger"];
    for old_format in [true, false] {
        let mut proof = original.clone();
        proof["vouchers"] = divergent["vouchers"].clone();
        proof["masters_after_post"] = json!({"state":"posted_under_changed_masters","trigger":"masters_moved","ledgers":["Private Changed Ledger"]});
        proof["error"] = json!({"code":"posted_under_changed_masters","message":"Posted to Tally, but these ledgers no longer resolve to the master you approved: Private Changed Ledger. Review the voucher in Tally and correct it there if it went to the wrong ledger. It is already posted, so do not rebuild this event."});
        if old_format {
            proof = super::super::redact_value(proof, super::super::Redaction::None);
        }
        let bytes = serde_json::to_vec_pretty(&proof).unwrap();
        masked.save_current_proof(&batch_id, &bytes);
        let mut saved = args.clone();
        saved["proof_sha256"] = json!(crate::agent::sha256_hex(&bytes));
        saved["offset"] = json!(0);
        // Unmasked, the names are there, so the check is not vacuous; the
        // message names no ledger in either format.
        let plain = server_with(super::super::Redaction::None)
            .call_tool_response("verify_import", saved.clone())
            .await
            .value;
        // The saved doubt is reported as the tool's error, with the page.
        assert_eq!(
            plain["structuredContent"]["result"]["error"]["code"], "posted_under_changed_masters",
            "{plain}"
        );
        for name in names {
            assert!(plain.to_string().contains(name), "{name}: {plain}");
        }
        assert_eq!(
            plain["structuredContent"]["result"]["error"]["message"],
            super::post::CHANGED_MASTERS_MESSAGE
        );
        // drop_narration drops narrations only: the names stay, and a
        // verification page carries no narration to drop.
        let narrations = server_with(super::super::Redaction::DropNarration)
            .call_tool_response("verify_import", saved.clone())
            .await
            .value;
        for name in names {
            assert!(
                narrations.to_string().contains(name),
                "{name}: {narrations}"
            );
        }
        assert!(
            !narrations.to_string().contains("\"narration\""),
            "{narrations}"
        );
        let later = server_with(super::super::Redaction::MaskParties)
            .call_tool_response("verify_import", saved)
            .await
            .value;
        assert_eq!(
            later["structuredContent"]["result"]["error"]["code"], "posted_under_changed_masters",
            "{later}"
        );
        for name in names {
            assert!(
                !later.to_string().contains(name),
                "{name} under mask_parties (old format {old_format}): {later}"
            );
        }
    }
}

/// Page 1 is served through the same step as every later page: from a saved
/// proof holding plain names, the first page carries them only under none.
#[test]
fn the_first_verification_page_masks_ledger_names_under_mask_parties() {
    let mut proof = divergent_verification();
    proof["masters_after_post"] = json!({"state":"posted_under_changed_masters","trigger":"masters_moved","ledgers":["Private Changed Ledger"]});
    let saved = super::super::redact_value(proof, super::super::Redaction::None);
    let bytes = serde_json::to_vec_pretty(&saved).unwrap();
    let (_, page) = served_verification_page(&bytes, 0).unwrap();
    let served = |redaction| {
        super::super::redact_tool_response("verify_import", json!({ "result": page }), redaction)
            .to_string()
    };
    let (plain, masked) = (
        served(super::super::Redaction::None),
        served(super::super::Redaction::MaskParties),
    );
    for name in ["Private Synthetic Party", "Private Changed Ledger"] {
        assert!(plain.contains(name), "{name}: {plain}");
        assert!(
            !masked.contains(name),
            "{name} under mask_parties: {masked}"
        );
    }
}

/// The first line names Tally's rejection only when Tally's own answer
/// reported every voucher of the post as not created; a partly created batch,
/// or a post whose vouchers were found or are not attributed, keeps the
/// `refused` line unchanged (#1108).
#[test]
fn a_post_summary_names_tally_s_rejection_only_when_every_voucher_was_reported_not_created() {
    let refused = "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open: check its vouchers in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.";
    let rejected =
        "Tally reported that this post created none of its vouchers: follow each voucher's next step.";
    let summary = |statuses: &[&str]| {
        let vouchers = statuses
            .iter()
            .map(|status| json!({ "status": status }))
            .collect::<Vec<_>>();
        with_post_span_summary(json!({ "state": "refused" }), &json!(vouchers))["summary"].clone()
    };
    assert_eq!(summary(&["tally_reported_not_created"]), rejected);
    assert_eq!(
        summary(&["tally_reported_not_created", "tally_reported_not_created"]),
        rejected
    );
    assert_eq!(
        summary(&["tally_reported_not_created", "posted_verified"]),
        refused
    );
    assert_eq!(summary(&["sent_not_attributed"]), refused);
    assert_eq!(summary(&["posted_verified"]), refused);
    assert_eq!(summary(&[]), refused);
}

/// #1633: a refusal by the mark's step or the span's count adds, after the line
/// that says what to check, that another change was made during the post, as
/// an example and never as the cause; no other refusal and no binding adds it.
#[test]
fn a_step_or_count_refusal_names_a_concurrent_change_after_what_to_check() {
    let line = super::span_identity::CONCURRENT_CHANGE_LINE;
    let matched = json!([{ "status": "matching_content_observed", "accounting_effective": true }]);
    for code in ["span_step_not_created", "span_count_mismatch"] {
        let summary = with_post_span_summary(json!({ "state": "refused", "code": code }), &matched)
            ["summary"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            summary.starts_with("ComplyEaze Bridge could not confirm which Tally vouchers"),
            "{code}: {summary}"
        );
        assert!(summary.ends_with(line), "{code}: {summary}");
        assert!(
            summary.contains("check each voucher in Tally before posting any of them again"),
            "{code}"
        );
    }
    // With no voucher matched by content, the line follows the plain refusal.
    let plain = with_post_span_summary(
        json!({ "state": "refused", "code": "span_step_not_created" }),
        &json!([]),
    )["summary"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        plain,
        format!("ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open: check its vouchers in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it. {line}")
    );
    // A mark that moved by less than the post created refuses with the same
    // code, so it reads the same line.
    assert_eq!(
        super::span_identity::concurrent_change_line_for(
            super::span_identity::SpanRefusal::StepNotCreated {
                step: 0,
                created: 2
            }
            .code()
        ),
        Some(line)
    );
    // A restore recorded by the same check is named after the line.
    let restored = with_post_span_summary(
        json!({
            "state": "refused",
            "code": "span_count_mismatch",
            "rollback_recorded": true,
            "other_batches_covered": {"count": 1},
        }),
        &matched,
    )["summary"]
        .as_str()
        .unwrap()
        .to_string();
    let at_line = restored.find(line).expect("the line");
    let at_restore = restored
        .find("This check also found the company's books restored")
        .expect("the restore sentence");
    assert!(at_line < at_restore, "{restored}");
    for (state, code) in [
        ("refused", "span_position_mismatch"),
        ("refused", "span_content_mismatch"),
        ("refused", "span_mark_went_back"),
        ("bound", "span_step_not_created"),
        ("unsettled", "span_count_mismatch"),
    ] {
        let summary = with_post_span_summary(json!({ "state": state, "code": code }), &matched)
            ["summary"]
            .clone();
        assert!(
            !summary.as_str().unwrap().contains(line),
            "{state} {code}: {summary}"
        );
    }
}

/// A refused binding whose vouchers the book matches by content says what the
/// book holds, and never that the vouchers are this post's (#1039). Only a
/// refused binding reads so.
#[test]
fn a_refused_binding_says_the_book_holds_vouchers_of_the_same_content() {
    let every = "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open. For each voucher it sent, the book holds a voucher with the same date, voucher type and ledger entries, but ComplyEaze Bridge cannot tell whether that one is this post's: check each voucher in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.";
    let some = "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open. For some vouchers it sent, the book holds a voucher with the same date, voucher type and ledger entries, but ComplyEaze Bridge cannot tell whether that one is this post's: check each voucher in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.";
    let refused = "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open: check its vouchers in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.";
    // A row is its status, or a content match with whether it counts in the
    // accounts.
    let summary = |state: &str, rows: &[Value]| {
        with_post_span_summary(json!({ "state": state }), &json!(rows))["summary"].clone()
    };
    let status = |status: &str| json!({ "status": status });
    let matched = |effective: bool| json!({ "status": "matching_content_observed", "accounting_effective": effective });
    assert_eq!(summary("refused", &[matched(true)]), every);
    assert_eq!(summary("refused", &[matched(true), matched(true)]), every);
    assert_eq!(
        summary("refused", &[matched(true), status("sent_not_attributed")]),
        some
    );
    assert_eq!(
        summary("refused", &[matched(true), status("duplicate_fingerprint")]),
        some
    );
    // A cancelled or optional match is not held in the accounts.
    assert_eq!(summary("refused", &[matched(true), matched(false)]), some);
    assert_eq!(summary("refused", &[matched(false)]), refused);
    for other in [
        "duplicate_fingerprint",
        "not_attributable",
        "sent_not_attributed",
    ] {
        assert_eq!(summary("refused", &[status(other)]), refused, "{other}");
    }
    for state in ["bound", "unsettled", "not_bound", "book_rolled_back"] {
        let own = summary(state, &[]);
        assert_eq!(summary(state, &[matched(true)]), own, "{state}");
    }
}

#[test]
fn each_post_span_binding_state_carries_its_own_plain_summary() {
    let states = [
        "bound",
        "refused",
        "unsettled",
        "not_bound",
        "book_rolled_back",
    ];
    let summaries: BTreeSet<String> = states
        .iter()
        .map(|state| {
            let report = with_post_span_summary(json!({ "state": state }), &json!([]));
            let summary = report["summary"].as_str().unwrap_or_default();
            assert!(!summary.is_empty(), "{state}: {report}");
            summary.to_owned()
        })
        .collect();
    assert_eq!(summaries.len(), states.len(), "{summaries:?}");
    let unobserved = with_post_span_summary(
        json!({ "state": "unsettled", "code": span_identity::BindUnsettled::EffectiveDateNotObserved.code() }),
        &json!([]),
    );
    let unobserved = unobserved["summary"].as_str().unwrap_or_default();
    assert!(
        unobserved.contains("check the vouchers in Tally before posting"),
        "{unobserved}"
    );
    assert!(!summaries.contains(unobserved), "{unobserved}");
    let not_applicable = with_post_span_summary(json!({ "state": "not_applicable" }), &json!([]));
    assert_eq!(not_applicable, json!({ "state": "not_applicable" }));
}

/// `record`'s bytes padded with trailing spaces to `size`, still valid JSON: a
/// record past the bound would parse whole if it were read uncapped (#837).
fn padded_record(record: &[u8], size: usize) -> Vec<u8> {
    let mut bytes = record.to_vec();
    bytes.resize(size, b' ');
    bytes
}

/// A masters record larger than `MAX_RECORD_BYTES` reads as a pending check,
/// the doubt an unreadable record is, never as its content; one at the bound
/// reads whole (#837).
#[test]
fn a_masters_record_past_the_record_bound_reads_as_a_pending_check() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("masters.json");
    let record = json!({"state": "verified"});
    let text = record.to_string();
    std::fs::write(
        &path,
        padded_record(text.as_bytes(), ledger::MAX_RECORD_BYTES),
    )
    .unwrap();
    assert_eq!(read_masters_record(&path), Some(record));
    std::fs::write(
        &path,
        padded_record(text.as_bytes(), ledger::MAX_RECORD_BYTES + 1),
    )
    .unwrap();
    assert_eq!(
        read_masters_record(&path),
        Some(json!({"state": MASTERS_CHECK_PENDING}))
    );
}

/// A saved invoice's HSN/SAC warnings are listed with the ledger and the group
/// marked as party names, and the plain warning goes last, after the warnings
/// the invoice and amendment guidance rewrite; an invoice with none adds
/// nothing.
#[test]
fn a_saved_invoices_hsn_warnings_are_listed_and_the_plain_warning_goes_last() {
    let invoice = |warnings: Value| -> ImportVoucher {
        serde_json::from_value(json!({
            "bridge_txn_id":"invoice-1","date":"20260801","voucher_type":"Sales",
            "voucher_number":"BP/26-27/0010",
            "invoice":{"voucher_type_name":"BRIDGE Sales","place_of_supply":"Rajasthan",
                "observed":{"voucher_type_guid":"g","party_state":"Rajasthan",
                    "party_registration_type":"Unregistered/Consumer","party_bill_wise":false,
                    "company_state":"Rajasthan","sales_ledgers":["Sales A","Sales B"],
                    "hsn_warnings":warnings}},
            "entries":[{"ledger":"Walk-in","amount":"1051.00","side":"Dr"}]
        }))
        .unwrap()
    };
    let marked = |name: &str| json!({ super::super::PARTY_NAME_MARKER: name });
    let mut warnings = json!(["first", "second"]);
    let listed = hsn_warnings_of(
        &[invoice(json!([
            {"code":"hsn_warning_not_six_digits","ledger":"Sales A","level":{"group":"Sub"},"characters":4},
            {"code":"hsn_warning_sac_for_goods","ledger":"Sales B","level":"company","characters":6}
        ]))],
        &mut warnings,
    );
    assert_eq!(
        serde_json::to_value(&listed).unwrap(),
        json!([
            {"code":"hsn_warning_not_six_digits","ledger":marked("Sales A"),"source":"group",
             "group":marked("Sub"),"characters":4},
            {"code":"hsn_warning_sac_for_goods","ledger":marked("Sales B"),"source":"company",
             "group":null,"characters":6}
        ])
    );
    assert_eq!(warnings, json!(["first", "second", INVOICE_HSN_WARNING]));
    let mut untouched = json!(["first"]);
    assert!(hsn_warnings_of(&[invoice(json!([]))], &mut untouched).is_empty());
    assert_eq!(untouched, json!(["first"]));
    // A verification result carries the same list, and no key without one.
    let warned = invoice(json!([
        {"code":"hsn_warning_sac_for_goods","ledger":"Sales B","level":"company","characters":6}
    ]));
    let mut proof = json!({"counts":{}});
    with_hsn_warnings(&mut proof, std::slice::from_ref(&warned));
    assert_eq!(
        serde_json::to_value(&proof["hsn_warnings"]).unwrap(),
        serde_json::to_value(super::invoice::hsn_warnings_json(&warned)).unwrap()
    );
    let mut plain = json!({"counts":{}});
    with_hsn_warnings(&mut plain, &[invoice(json!([]))]);
    assert_eq!(plain, json!({"counts":{}}));
}

// bridge#724: a voucher written without a number is numbered by its voucher
// type, so the build reads each such voucher's type after its mark and writes
// nothing unless every one reads Automatic with existing numbers retained.

/// The requests a build sends up to and including its numbering read.
fn through_build_numbering(manual: &[&str]) -> Vec<ScenarioPlan> {
    let cycle = import_family_cycle_plans();
    [
        mode_tests::licensed_import_probe(),
        cycle[..16].to_vec(),
        build_numbering_plans(manual),
    ]
    .concat()
}

/// A whole build's requests, its numbering read answered by `numbering`. A
/// voucher that carries its own number is read for like any other.
fn whole_build(numbering: Vec<ScenarioPlan>) -> Vec<ScenarioPlan> {
    let cycle = import_family_cycle_plans();
    let probe = mode_tests::licensed_import_probe();
    let plans = [
        probe.clone(),
        cycle[..16].to_vec(),
        numbering,
        cycle[4..10].to_vec(),
        build_preflight_plans(),
        probe,
    ]
    .concat();
    assert_eq!(plans.len(), QUALIFIED_BUILD_REQUESTS);
    plans
}

fn numbering_server(directory: &std::path::Path, port: u16) -> Server {
    Server::new(crate::agent::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port,
        },
        data_dir: directory.into(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

fn written_files(directory: &std::path::Path) -> usize {
    fs::read_dir(directory.join("imports"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "xml"))
                .count()
        })
        .unwrap_or(0)
}

#[tokio::test]
async fn a_numberless_journal_into_a_manual_journal_type_is_refused_and_no_file_is_written() {
    let plans = through_build_numbering(&["Journal"]);
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = numbering_server(directory.path(), simulator.address().port());
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(1);
    let built = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await
        .unwrap();
    let result = &built.payload["result"];
    assert_eq!(result["state"], "refused", "{result}");
    assert_eq!(result["reason"], "import_voucher_numbering_not_automatic");
    assert_eq!(
        result["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"manual","duplicates":"not_prevented"}}])
    );
    assert!(result["next_step"]
        .as_str()
        .unwrap()
        .starts_with("No file was written."));
    assert_eq!(simulator.finish().unwrap().len(), expected);
    assert_eq!(written_files(directory.path()), 0);
}

/// The Journal type reads Automatic with its series set to renumber: the
/// build refuses under its own reason with the build's next step, sends
/// nothing after the numbering read and writes no file.
#[tokio::test]
async fn a_numberless_journal_into_a_journal_type_set_to_renumber_is_refused_and_no_file_is_written(
) {
    let plans = super::numbering_fixtures::with_sub_method(
        through_build_numbering(&[]),
        "Journal",
        "<NUMBERINGSUBMETHOD>Auto Renumber</NUMBERINGSUBMETHOD>",
    );
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = numbering_server(directory.path(), simulator.address().port());
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(1);
    let built = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await
        .unwrap();
    let result = &built.payload["result"];
    assert_eq!(result["state"], "refused", "{result}");
    assert_eq!(result["reason"], "import_voucher_numbering_not_retain");
    assert_eq!(
        result["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"automatic","sub_method":"auto_renumber","duplicates":"not_prevented"}}])
    );
    assert_eq!(result["next_step"], post::numbering::BUILD_NEXT_STEP);
    assert_eq!(simulator.finish().unwrap().len(), expected);
    assert_eq!(written_files(directory.path()), 0);
}

/// The Journal type reads Automatic and its series prints no sub-method: the
/// build refuses under the same reason, says the sub-method was absent, and
/// writes no file.
#[tokio::test]
async fn a_numberless_journal_into_an_automatic_type_that_prints_no_sub_method_is_refused() {
    let plans =
        super::numbering_fixtures::with_sub_method(through_build_numbering(&[]), "Journal", "");
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = numbering_server(directory.path(), simulator.address().port());
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(1);
    let built = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await
        .unwrap();
    let result = &built.payload["result"];
    assert_eq!(result["state"], "refused", "{result}");
    assert_eq!(result["reason"], "import_voucher_numbering_not_retain");
    assert_eq!(
        result["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"automatic","sub_method":"absent","duplicates":"not_prevented"}}])
    );
    assert_eq!(simulator.finish().unwrap().len(), expected);
    assert_eq!(written_files(directory.path()), 0);
}

/// A numberless Journal built through the tool into a Journal type set to
/// renumber, under a response budget of `max_bytes`: the tool's whole answer,
/// and that no file was written.
async fn refused_build_under(max_bytes: usize) -> Value {
    let plans = super::numbering_fixtures::with_sub_method(
        through_build_numbering(&[]),
        "Journal",
        "<NUMBERINGSUBMETHOD>Auto Renumber</NUMBERINGSUBMETHOD>",
    );
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let mut server = numbering_server(directory.path(), simulator.address().port());
    server.settings.max_bytes = max_bytes;
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(1);
    let response = server
        .call_tool("build_import_xml", serde_json::to_value(input).unwrap())
        .await;
    assert_eq!(written_files(directory.path()), 0);
    response
}

/// The build's side of the budget: at the least budget that carries a
/// numbering refusal's next step, a refused build is answered whole through
/// the tool, and so is the same answer naming four voucher types.
#[tokio::test]
async fn a_refused_build_is_answered_whole_at_the_guidance_budget() {
    const BUDGET: usize = post::numbering::GUIDANCE_MIN_RESPONSE_BUDGET;
    let response = refused_build_under(BUDGET).await;
    let whole = |result: &Value, types: usize| {
        assert_eq!(
            result["reason"], "import_voucher_numbering_not_retain",
            "{result}"
        );
        assert_eq!(
            result["refused_types"].as_array().map(Vec::len),
            Some(types),
            "{result}"
        );
        assert_eq!(result["next_step"], post::numbering::BUILD_NEXT_STEP);
    };
    whole(&response["structuredContent"]["result"], 1);
    let framed = super::numbering_fixtures::four_types_through_the_caps(
        response["structuredContent"].clone(),
        "/result",
        BUDGET,
    )
    .expect("an answer naming four voucher types fits the budget");
    whole(&framed["result"]["structuredContent"]["result"], 4);
}

/// Under that budget, down to the general floor of 4,096, a refused build is
/// still the numbering refusal, with its reason and the refused voucher type
/// and without the next step. It does not become `agent_response_too_large`.
#[tokio::test]
async fn a_refused_build_keeps_its_reason_and_types_at_the_general_floor() {
    const FLOOR: usize = crate::agent::REMEDIATION_MIN_RESPONSE_BUDGET;
    const { assert!(FLOOR < post::numbering::GUIDANCE_MIN_RESPONSE_BUDGET) };
    let response = refused_build_under(FLOOR).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(
        result["reason"], "import_voucher_numbering_not_retain",
        "{response}"
    );
    assert_eq!(
        result["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"automatic","sub_method":"auto_renumber","duplicates":"not_prevented"}}]),
        "{response}"
    );
    assert!(result.get("next_step").is_none(), "{response}");
    assert!(response.to_string().len() <= FLOOR, "{response}");
}

/// One numbered Journal built against `numbering`: the build's result, how
/// many requests it sent and how many files it wrote.
async fn numbered_journal_built_against(plans: Vec<ScenarioPlan>) -> (Value, usize, usize) {
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = numbering_server(directory.path(), simulator.address().port());
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(1);
    input.vouchers[0].voucher_number = Some("TEST-1".into());
    let built = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await
        .unwrap();
    (
        built.payload["result"].clone(),
        simulator.finish().unwrap().len(),
        written_files(directory.path()),
    )
}

/// #2233: beside a Store package's copy of the data folder whose journal holds
/// a batch, a build is refused under the admission lock: it writes no file and
/// no journal record, and the copy is left as it was.
#[tokio::test]
async fn a_build_beside_a_second_journal_is_refused_and_writes_nothing() {
    use super::split_journal::{tests::layout, SplitJournal, IMPORT_JOURNAL_SPLIT, LOCAL_APP_DATA};
    let at = layout();
    let other = at.copy.join(super::local_data::JOURNAL_FILE);
    fs::write(&other, super::local_data::tests::journal(true)).unwrap();
    let simulator =
        SequenceSimulator::spawn(whole_build(build_numbering_plans(&[]))).expect("build plan");
    let server = numbering_server(&at.data, simulator.address().port());
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(1);
    input.vouchers[0].voucher_number = Some("TEST-1".into());
    let failure = LOCAL_APP_DATA
        .scope(
            at.local.clone(),
            server.build_import_xml(&serde_json::to_value(input).unwrap()),
        )
        .await
        .err()
        .expect("refused");
    simulator.cancel();
    assert_eq!(failure.code, IMPORT_JOURNAL_SPLIT);
    assert_eq!(failure.cause, Some(SplitJournal::OtherHoldsBatches.cause()));
    assert_eq!(written_files(&at.data), 0);
    assert!(!at.data.join(super::local_data::JOURNAL_FILE).exists());
    assert_eq!(
        fs::read(&other).unwrap(),
        super::local_data::tests::journal(true)
    );
}

/// The numbering read with the Journal type numbered Manual and its series'
/// duplicate setting read as prevented (the capture reads it as not).
fn manual_journal_preventing_duplicates() -> Vec<ScenarioPlan> {
    super::numbering_fixtures::with_series_text(
        build_numbering_plans(&["Journal"]),
        "Journal",
        "<PREVENTDUPLICATES>No</PREVENTDUPLICATES>",
        "<PREVENTDUPLICATES>Yes</PREVENTDUPLICATES>",
    )
}

/// A Journal that carries its own number, into a Journal type numbered
/// Manual with duplicate numbers prevented: Tally keeps the number there, so
/// it is built, after the numbering read like every other voucher.
#[tokio::test]
async fn a_journal_carrying_its_own_number_is_built_into_a_manual_type_after_the_numbering_read() {
    let (result, requests, files) =
        numbered_journal_built_against(whole_build(manual_journal_preventing_duplicates())).await;
    assert_eq!(result["voucher_count"], 1, "{result}");
    assert_eq!(requests, QUALIFIED_BUILD_REQUESTS);
    assert_eq!(files, 1);
}

/// The same Journal into a Manual type that allows duplicate numbers: a held
/// number would make a second voucher that nothing notices, so it is refused,
/// saying what was read, and nothing is written.
#[tokio::test]
async fn a_journal_carrying_its_own_number_is_refused_by_a_manual_type_that_allows_duplicates() {
    // The captured Journal series prevents no duplicates.
    let (result, _, files) =
        numbered_journal_built_against(through_build_numbering(&["Journal"])).await;
    assert_eq!(result["state"], "refused", "{result}");
    assert_eq!(
        result["reason"], "import_voucher_numbering_not_automatic",
        "{result}"
    );
    assert_eq!(
        result["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"manual","duplicates":"not_prevented"}}]),
        "{result}"
    );
    assert_eq!(files, 0);
}

/// The same numbered Journal into an Automatic type. Under Automatic
/// numbering Tally discards the number, so the type must retain existing
/// numbers, as for a voucher without one: `Auto Retain` builds, and a type set
/// to renumber, one that prints no sub-method or one not recognised, and
/// Automatic (Manual Override) refuse under the same two codes, with nothing
/// written.
#[tokio::test]
async fn a_numbered_journal_into_an_automatic_type_is_held_to_auto_retain() {
    use super::numbering_fixtures::{with_series_text, with_sub_method};
    let (result, requests, files) =
        numbered_journal_built_against(whole_build(build_numbering_plans(&[]))).await;
    assert_eq!(result["voucher_count"], 1, "{result}");
    assert_eq!((requests, files), (QUALIFIED_BUILD_REQUESTS, 1));

    let journal = |observed: Value| json!([{"voucher_type":"Journal","observed":observed}]);
    for (plans, reason, refused) in [
        (
            with_sub_method(
                through_build_numbering(&[]),
                "Journal",
                "<NUMBERINGSUBMETHOD>Auto Renumber</NUMBERINGSUBMETHOD>",
            ),
            "import_voucher_numbering_not_retain",
            journal(
                json!({"observation":"observed","method":"automatic","sub_method":"auto_renumber","duplicates":"not_prevented"}),
            ),
        ),
        (
            with_sub_method(through_build_numbering(&[]), "Journal", ""),
            "import_voucher_numbering_not_retain",
            journal(
                json!({"observation":"observed","method":"automatic","sub_method":"absent","duplicates":"not_prevented"}),
            ),
        ),
        (
            with_sub_method(
                through_build_numbering(&[]),
                "Journal",
                "<NUMBERINGSUBMETHOD>Auto Renumber On Insert</NUMBERINGSUBMETHOD>",
            ),
            "import_voucher_numbering_not_retain",
            journal(
                json!({"observation":"observed","method":"automatic","sub_method":"unrecognised","duplicates":"not_prevented"}),
            ),
        ),
        (
            with_series_text(
                through_build_numbering(&[]),
                "Journal",
                "<NUMBERINGMETHOD>Automatic</NUMBERINGMETHOD>",
                "<NUMBERINGMETHOD>Automatic (Manual Override)</NUMBERINGMETHOD>",
            ),
            "import_voucher_numbering_not_automatic",
            journal(
                json!({"observation":"observed","method":"automatic_manual_override","duplicates":"not_prevented"}),
            ),
        ),
    ] {
        let expected = plans.len();
        let (result, requests, files) = numbered_journal_built_against(plans).await;
        assert_eq!(result["state"], "refused", "{reason}: {result}");
        assert_eq!(result["reason"], reason, "{result}");
        assert_eq!(result["refused_types"], refused, "{reason}");
        assert_eq!((requests, files), (expected, 0), "{reason}");
    }
}

/// A numbered and a numberless Journal into a Journal type numbered Manual:
/// the batch is refused for the numberless one only (the numbered one alone
/// is built, above), so the type is named once and the code is not-Automatic.
#[tokio::test]
async fn a_numbered_journal_beside_a_numberless_one_into_a_manual_type_is_refused_for_the_latter() {
    let plans = through_build_numbering(&["Journal"]);
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = numbering_server(directory.path(), simulator.address().port());
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(2);
    input.vouchers[0].voucher_number = Some("TEST-1".into());
    let built = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await
        .unwrap();
    assert_eq!(
        built.payload["result"]["reason"], "import_voucher_numbering_not_automatic",
        "{}",
        built.payload
    );
    assert_eq!(
        built.payload["result"]["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"manual","duplicates":"not_prevented"}}])
    );
    assert_eq!(written_files(directory.path()), 0);
}

#[tokio::test]
async fn a_build_in_education_mode_is_refused_by_the_numbering_read() {
    // The numbering read's own mode probe reads the book in Education.
    let mut plans = through_build_numbering(&[]);
    let at = plans.len() - BUILD_NUMBERING_PLANS;
    plans.truncate(at);
    plans.extend(mode_tests::import_profile_probe("education"));
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = numbering_server(directory.path(), simulator.address().port());
    let mut input = captured_catalogue_payload();
    input.vouchers.truncate(1);
    let Err(failure) = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await
    else {
        panic!("a build in Education is refused")
    };
    assert_eq!(failure.code, "masters_education_unqualified");
    assert_eq!(written_files(directory.path()), 0);
}

/// A voucher number that is empty, or has white space at either end, is
/// refused before the numbering is read (an empty one as invalid text, one
/// with white space as an invalid number): nothing reaches the numbering
/// check and no file is written.
#[tokio::test]
async fn a_blank_voucher_number_is_refused_before_the_numbering_read() {
    for (blank, code) in [
        ("", "voucher_text_invalid"),
        ("  ", "voucher_number_invalid"),
    ] {
        let plans = through_build_numbering(&["Journal"]);
        let simulator = SequenceSimulator::spawn(plans).expect("build plan");
        let directory = tempfile::tempdir().unwrap();
        let server = numbering_server(directory.path(), simulator.address().port());
        let mut input = captured_catalogue_payload();
        input.vouchers.truncate(1);
        input.vouchers[0].voucher_number = Some(blank.into());
        let Err(failure) = server
            .build_import_xml(&serde_json::to_value(input).unwrap())
            .await
        else {
            panic!("a blank number is refused: {blank:?}")
        };
        assert_eq!(failure.code, code, "{blank:?}");
        assert_eq!(written_files(directory.path()), 0, "{blank:?}");
    }
}

/// The batch limit at the build: 50 vouchers are a route with posting on and a pointer to the
/// setting with it off; 51 are refused either way with the rebuild route, which forbids importing
/// this file once a rebuilt batch is posted. Every text that offers two routes warns both ways.
#[tokio::test]
async fn the_build_names_the_route_at_the_batch_limit_and_never_both_routes() {
    let limit = ledger::MAX_BATCH_POST_VOUCHERS;
    for (writes_enabled, voucher_count) in [
        (true, limit),
        (true, limit + 1),
        (false, limit),
        (false, limit + 1),
    ] {
        let simulator = SequenceSimulator::spawn(whole_build(build_numbering_plans(&[])))
            .expect("captured build plan");
        let directory = tempfile::tempdir().unwrap();
        let server = Server::new(crate::agent::Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: simulator.address().port(),
            },
            data_dir: directory.path().into(),
            max_rows: 10,
            max_bytes: 400_000,
            redaction: crate::agent::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::from_enabled(writes_enabled),
            master_writes_enabled: false,
            audit_enabled: false,
        });
        let mut input = captured_catalogue_payload();
        input.vouchers.truncate(1);
        while input.vouchers.len() < voucher_count {
            let mut extra = input.vouchers[0].clone();
            extra.bridge_txn_id = format!("txn-extra-{}", input.vouchers.len());
            input.vouchers.push(extra);
        }
        let built = server
            .build_import_xml(&serde_json::to_value(input).unwrap())
            .await
            .unwrap();
        let result = &built.payload["result"];
        assert_eq!(result["voucher_count"], voucher_count);
        let first = result["warnings"][0].as_str().unwrap();
        let next_step = result["next_step"].as_str().unwrap();
        let over = voucher_count > limit;
        assert_eq!(
            first.contains("as import_post_batch_too_large ("),
            over,
            "{writes_enabled} {voucher_count}: {first}"
        );
        if over {
            assert!(
                first.contains("build it again in batches of at most 50 vouchers"),
                "{first}"
            );
            assert!(
                first.contains(
                    "Once any of those batches is posted or imported, never import this file"
                ),
                "{first}"
            );
            assert!(!first.contains("is posted, never import"), "{first}");
            assert_eq!(
                first.contains("once Allow voucher posting is on"),
                !writes_enabled,
                "{first}"
            );
            assert!(next_step.starts_with("Confirm the loaded company matches this batch"));
        } else if writes_enabled {
            assert!(next_step.starts_with("Call post_import"), "{next_step}");
            assert!(
                first.contains("an import after a post is not checked against it"),
                "{first}"
            );
            assert!(
                first.contains(
                    "If this file was already imported in Tally, do not call post_import"
                ),
                "{first}"
            );
        } else {
            assert!(next_step.starts_with("Tell the user that this connection cannot post."));
            for text in [first, next_step] {
                assert!(
                    text.contains("Once this batch is posted, do not import this file"),
                    "{text}"
                );
                assert!(
                    text.contains("If this file is imported first, post_import"),
                    "{text}"
                );
            }
        }
        drop(simulator);
    }
}

#[test]
fn the_rebuild_route_is_offered_only_for_a_batch_over_the_limit() {
    let on = native_post_route("import_post_batch_too_large", true);
    assert!(
        on.starts_with(" To post it with ComplyEaze Bridge, build it again"),
        "{on}"
    );
    assert!(on.ends_with(" Otherwise import"), "{on}");
    let off = native_post_route("import_post_batch_too_large", false);
    assert!(
        off.starts_with(" To post it with ComplyEaze Bridge once Allow voucher posting is on,"),
        "{off}"
    );
    for code in [
        "import_post_numbered_journal_unsupported",
        "import_review_layout_text",
        "import_post_requires_one_voucher",
    ] {
        assert_eq!(native_post_route(code, true), " Import", "{code}");
        assert_eq!(native_post_route(code, false), " Import", "{code}");
    }
}

/// A folded twin directly under Tally's root shows the root as Tally sent it, not as the
/// decoders' working marker; a group a user named Primary and an absent parent are as read.
#[test]
fn a_folded_twin_under_the_reserved_root_shows_the_root_as_tally_sent_it() {
    let root = format!(
        "{} Primary",
        bridge_tally_protocol::TALLY_SANITIZED_ROOT_MARKER
    );
    let twins = FoldedTwins {
        requested: "Profit & Loss A/c".to_string(),
        live: vec![
            ("Profit & Loss A/c".to_string(), Some(root)),
            (
                "Profit and Loss A/c".to_string(),
                Some("Primary".to_string()),
            ),
            ("Profit &amp; Loss A/c".to_string(), None),
        ],
        through_alias: Default::default(),
        has_alias: false,
    };
    let shown = folded_live_ledgers_json(&twins);
    assert_eq!(shown[0]["parent"], "&#4; Primary");
    assert_eq!(shown[1]["parent"], "Primary");
    assert_eq!(shown[2]["parent"], Value::Null);
}

/// Tally's own import catalogue of a book whose ledgers carry aliases, after the aliases keyed on
/// its screen and after two ledgers were created with one each by import (`alias-lab-1688`).
fn alias_lab_catalogue(bytes: &[u8]) -> bridge_tally_protocol::StandardLedgerCatalogV2 {
    let xml = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .expect("UTF-16LE");
    crate::tally::standard_ledger_catalog::parse_import_ledger_catalog_response(
        &xml,
        "BRIDGE ALIAS LAB",
        "021bda0c-b1b1-44c8-8279-5212ce87c9c7",
    )
    .expect("the captured import catalogue parses")
}

/// On the captured catalogues, each alias names its ledger in `alias_of` as Tally lists it, at both
/// points the lab read; the screen's alias typed in capitals names none.
#[test]
fn each_captured_alias_names_its_ledger_and_a_case_variant_names_none() {
    let screen = alias_lab_catalogue(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/alias-lab-1688/k3-cv2.utf16le.xml"
    ));
    let imported = alias_lab_catalogue(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/alias-lab-1688/i1-cv2.utf16le.xml"
    ));
    let screen_rows = [
        ("Lab Plain Alias", Some("Lab Plain Ledger"), "near_miss"),
        ("Lab Other First", Some("Lab Other Ledger"), "near_miss"),
        ("Lab Other Second", Some("Lab Other Ledger"), "near_miss"),
        ("Lab Caf\u{e9} Sales", Some("Lab Sales"), "near_miss"),
        ("LAB PLAIN ALIAS", None, "near_miss"),
    ];
    let imported_rows = [
        ("Lab Shape Alias", Some("Lab Alias Shape"), "near_miss"),
        (
            "\u{932}\u{948}\u{92c} \u{916}\u{93e}\u{924}\u{93e}",
            Some("Lab Alias Script"),
            "missing",
        ),
    ];
    for (catalogue, rows) in [
        (&screen, &screen_rows[..]),
        (&imported, &screen_rows[..]),
        (&imported, &imported_rows[..]),
    ] {
        let names = rows.iter().map(|(name, _, _)| *name).collect::<Vec<_>>();
        let report = alias_report(&names, catalogue.catalog());
        assert_eq!(report.len(), rows.len());
        for ((name, owner, state), entry) in rows.iter().zip(&report) {
            assert_eq!(alias_of(entry), *owner, "{name}: {entry}");
            assert_eq!(entry["match_state"], *state, "{name}: {entry}");
        }
    }
}

/// #2433: a company list that holds a marked company, one whose name no
/// request can carry, still builds a batch for an unmarked company in the same
/// book. Before, the list was refused for every company in it. The build reads
/// what it read before, and the batch is the same.
#[tokio::test]
async fn an_unmarked_company_builds_beside_a_marked_one() {
    let marked = "<COMPANY NAME=\"Lab&#x1;\"><GUID>00000000-0000-4000-8000-000000002433</GUID><COMPANYNUMBER>2</COMPANYNUMBER><BOOKSFROM>20260401</BOOKSFROM></COMPANY></COLLECTION>";
    let mut lists = 0;
    let plans = whole_build(build_numbering_plans(&[]))
        .into_iter()
        .map(|mut plan| {
            let body = plan.fixture.body().into_owned();
            if body.contains("<COLLECTION><COMPANY NAME=\"WR2 Unicode Lab\">") {
                lists += 1;
                plan.fixture = Fixture::SyntheticXml(body.replace("</COLLECTION>", marked));
            }
            plan
        })
        .collect::<Vec<_>>();
    assert!(lists > 0, "the build's company lists were found");
    let simulator = SequenceSimulator::spawn(plans).expect("captured build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = numbering_server(directory.path(), simulator.address().port());
    let built = server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).unwrap())
        .await
        .expect("the unmarked company builds");
    assert_eq!(built.payload["result"]["voucher_count"], 2);
    let requests = simulator.finish().unwrap();
    assert_eq!(
        requests.len(),
        QUALIFIED_BUILD_REQUESTS,
        "the same reads as before"
    );
}

/// Each dispatch lease refusal answers with its declared code, and the failure it makes carries
/// the same bytes as the string the lease returned before it was typed (#1942).
#[test]
fn a_dispatch_lease_refusal_answers_with_its_declared_admission_code() {
    for (refusal, code, text) in [
        (
            LockSetError::Busy,
            ImportFileCode::AdmissionBusy,
            "import_admission_busy",
        ),
        (
            LockSetError::Unavailable,
            ImportFileCode::AdmissionLockUnavailable,
            "import_admission_lock_unavailable",
        ),
    ] {
        assert_eq!(lease_refusal(refusal), code);
        let failure = super::super::ToolFailure::from(lease_refusal(refusal));
        assert_eq!(failure.code, text);
        assert_eq!(
            failure.code,
            super::super::ToolFailure::from(text.to_string()).code
        );
    }
}

/// What `live_evidence` names for each invoice class: a Credit Note, a Debit
/// Note and a Purchase rest on the one post of each that a source build made
/// and verified on a synthetic lab book on 5 Dec 2026 (#2346, #628); a Sales
/// invoice keeps its hand-keyed reads and hand imports.
#[test]
fn live_evidence_names_the_lab_post_for_each_note_and_the_purchase() {
    let voucher = |kind: &str| -> ImportVoucher {
        serde_json::from_value(json!({
            "bridge_txn_id": "evidence-1", "date": "20260801", "voucher_type": kind,
            "entries": []
        }))
        .expect(kind)
    };
    for (kind, observation, report) in [
        (
            "Credit Note",
            "one_bridge_post_verified_on_one_synthetic_lab_book",
            "docs/agent/README.md",
        ),
        (
            "Debit Note",
            "one_bridge_post_verified_on_one_synthetic_lab_book",
            "docs/agent/README.md",
        ),
        (
            "Purchase",
            "one_bridge_post_verified_on_one_synthetic_lab_book",
            "docs/agent/README.md",
        ),
        (
            "Sales",
            "hand_keyed_reads_and_hand_imports_not_bridge_posted",
            "docs/tally/TALLY_PROTOCOL_REFERENCE_VOUCHER_WRITES.md",
        ),
    ] {
        assert_eq!(
            live_evidence(&[voucher(kind)]),
            vec![json!({"observation": observation, "report": report, "voucher_types": [kind]})],
            "{kind}"
        );
    }
}
