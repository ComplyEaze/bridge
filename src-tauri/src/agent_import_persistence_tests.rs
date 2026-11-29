use super::*;
use std::collections::BTreeMap;
use std::fs::OpenOptions;

fn line() -> ImportLedgerLine {
    serde_json::from_value(json!({
        "batch_id":"batch-proof", "company_guid":"00000000-0000-4000-8000-000000000001",
        "txn_ids":[], "date_from":"20260901", "date_to":"20260901", "sha256":"hash",
        "built_at":"2026-09-06T00:00:00Z", "status":"verified", "vouchers":[],
        "pre_import_mark":{"kind":"company_high_water", "value":10, "master_value":10}
    }))
    .unwrap()
}

#[tokio::test]
async fn uncertain_build_retains_xml_journal_and_exact_recovery_error() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path().join("imports");
    fs::create_dir(&imports).unwrap();
    let ledger = directory.path().join("agent-import-ledger.jsonl");
    fs::write(&ledger, b"previous\n").unwrap();
    // The actual partial append survives when rollback cannot truncate its handle.
    struct CannotRollback {
        reader: fs::File,
        writer: fs::File,
    }
    impl ImportLedgerWriter for CannotRollback {
        fn length(&mut self) -> std::io::Result<u64> {
            self.reader.metadata().map(|m| m.len())
        }
        fn append(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.writer.write_all(&bytes[..3])?;
            Err(std::io::Error::other("injected partial write"))
        }
        fn sync(&mut self) -> std::io::Result<()> {
            self.writer.sync_data()
        }
        fn sync_entry(&mut self) -> std::io::Result<()> {
            Ok(())
        }
        fn truncate(&mut self, length: u64) -> std::io::Result<()> {
            self.reader.set_len(length)
        }
    }
    let mut writer = CannotRollback {
        reader: fs::File::open(&ledger).unwrap(),
        writer: OpenOptions::new().append(true).open(&ledger).unwrap(),
    };
    let update = line();
    let persisted = persist_build(&imports, &update, b"<retained-batch/>", || {
        append_import_ledger_bytes(&mut writer, b"next status\n")
    })
    .unwrap();
    let Persisted::Incomplete(code) = persisted else {
        panic!("not incomplete: {persisted:?}")
    };
    assert_eq!(
        code,
        FailureCode::from(ImportFileCode::JournalRollbackFailed)
    );
    assert_eq!(
        fs::read(imports.join("batch-proof.xml")).unwrap(),
        b"<retained-batch/>"
    );
    let journal: Value = serde_json::from_slice(
        &fs::read(imports.join(BUILD_TRANSACTION).join("update.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(journal["batch_id"], update.batch_id);
    assert_eq!(
        require_settled(&imports),
        Err(ImportPublicationCode::BuildRecoveryRequired)
    );
    let server = Server::new(crate::agent::Settings {
        endpoint: bridge_tally_transport::TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 256,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let result = json!({"isError":true,"content":[],"structuredContent":{"result":{
        "batch_id":update.batch_id,"error":{"code":code.as_str()}}}});
    assert_eq!(
        server.lock_import_admission().err(),
        Some("import_publication_recovery_required".into())
    );
    assert_eq!(
        server.lock_import_admission_shared().err(),
        Some("import_publication_recovery_required".into())
    );
    for result in [
        result,
        crate::agent::response_too_large("build_import_xml", code.as_str()),
    ] {
        let mut wire = Vec::new();
        crate::agent::agent_protocol::finish_response(
            &server,
            &mut wire,
            json!(1),
            Ok(result),
            None,
            Some(update.batch_id.clone()),
            true,
        )
        .await
        .unwrap();
        let response: Value = serde_json::from_slice(&wire).unwrap();
        assert_eq!(
            response["error"]["message"],
            "import_ledger_rollback_failed"
        );
        assert_eq!(response["error"]["data"]["batch_id"], update.batch_id);
        assert!(wire.len() <= 256);
    }
}

#[test]
fn confirmed_build_rollback_removes_only_the_uncommitted_batch() {
    let directory = tempfile::tempdir().unwrap();
    let result = persist_build(directory.path(), &line(), b"<uncommitted/>", || {
        Err(ImportFileCode::FilePermissionsFailed.into())
    });
    assert_eq!(result, Err(ImportFileCode::FilePermissionsFailed.into()));
    assert!(!directory.path().join("batch-proof.xml").exists());
    assert_eq!(require_settled(directory.path()), Ok(()));
}

#[test]
fn failed_xml_cleanup_retains_its_journal_and_recovery_id() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let path = imports.join("batch-proof.xml");
    let result = persist_build(imports, &line(), b"<retained/>", || {
        // Keep the real XML bytes, but make remove_file fail portably.
        fs::rename(&path, imports.join(BUILD_TRANSACTION).join("retained.xml")).unwrap();
        fs::create_dir(&path).unwrap();
        Err(ImportLedgerCode::Unavailable.into())
    });
    assert_eq!(
        result,
        Ok(Persisted::Incomplete(
            ImportPublicationCode::BuildRecoveryRequired.into()
        ))
    );
    assert_eq!(
        fs::read(imports.join(BUILD_TRANSACTION).join("retained.xml")).unwrap(),
        b"<retained/>"
    );
    let journal: Value = serde_json::from_slice(
        &fs::read(imports.join(BUILD_TRANSACTION).join("update.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(journal["batch_id"], "batch-proof");
    assert_eq!(
        require_settled(imports),
        Err(ImportPublicationCode::BuildRecoveryRequired)
    );
}

#[test]
fn partial_xml_stage_keeps_a_journal_and_never_exposes_the_importable_name() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path().join("imports");
    fs::create_dir(&imports).unwrap();
    let result = persist_build_with_stage(
        &imports,
        &line(),
        b"<complete-batch/>",
        || panic!("ledger append must not run"),
        |path, bytes| {
            write_private(path, &bytes[..5])?;
            Err(ImportAckCode::ImportFileWriteFailed)
        },
        clear_transaction_folder,
    );
    assert_eq!(
        result,
        Ok(Persisted::Incomplete(
            ImportAckCode::ImportFileWriteFailed.into()
        ))
    );
    assert!(!imports.join("batch-proof.xml").exists());
    assert_eq!(
        fs::read(imports.join(BUILD_TRANSACTION).join("batch.xml")).unwrap(),
        b"<comp"
    );
    let journal: Value = serde_json::from_slice(
        &fs::read(imports.join(BUILD_TRANSACTION).join("update.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(journal["batch_id"], "batch-proof");
    assert_eq!(
        require_settled(&imports),
        Err(ImportPublicationCode::BuildRecoveryRequired)
    );
}

#[tokio::test]
async fn staged_build_failures_retain_recorded_batch_identity_through_framing() {
    let metadata: Value = serde_json::from_str(include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.json"
    ))
    .unwrap();
    // The safe build fields from the recorded namespace qualification. The
    // renderer commitment below must reproduce the actual imported file.
    let batch: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":metadata["batch_id"], "identity_scheme":"batch_v1",
        "company_guid":"61c6de69-1748-461c-ad3f-162cb949df9f",
        "company":{"name":"WR2 Unicode Lab", "guid":"61c6de69-1748-461c-ad3f-162cb949df9f",
            "company_number":"100004", "books_from":"20260401"},
        "txn_ids":[metadata["caller_id"]], "date_from":"20260907", "date_to":"20260907",
        "sha256":metadata["import_file_sha256"], "built_at":"2026-09-06T21:40:26.641Z", "status":"built", "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water", "value":8, "master_value":219},
        "vouchers":[{"bridge_txn_id":metadata["caller_id"], "date":"20260907",
            "voucher_type":"Journal", "narration":"Bridge MCP batch namespace qualification",
            "reference":null, "voucher_number":null,
            "entries":[{"ledger":"Bridge Nested Debtor WR4", "amount":"12.61", "side":"Dr"},
                {"ledger":"Cash", "amount":"12.61", "side":"Cr"}]}]
    })).unwrap();
    let xml = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &batch.vouchers,
        &batch.batch_id,
    );
    assert_eq!(sha256_hex(xml.as_bytes()), batch.sha256);
    for stage_failure in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let imports = directory.path().join("imports");
        fs::create_dir(&imports).unwrap();
        let target = imports.join(format!("{}.xml", batch.batch_id));
        if !stage_failure {
            // A destination directory makes the actual rename fail on both
            // supported platforms, while leaving the staged bytes intact.
            fs::create_dir(&target).unwrap();
        }
        let result = persist_build_with_stage(
            &imports,
            &batch,
            xml.as_bytes(),
            || panic!("publication failure must precede ledger append"),
            |path, bytes| {
                write_private(path, if stage_failure { &bytes[..5] } else { bytes })?;
                if stage_failure {
                    Err(ImportAckCode::ImportFileWriteFailed)
                } else {
                    Ok(())
                }
            },
            clear_transaction_folder,
        );
        assert_eq!(
            result,
            Ok(Persisted::Incomplete(
                ImportAckCode::ImportFileWriteFailed.into()
            ))
        );
        let retained: ImportLedgerLine = serde_json::from_slice(
            &fs::read(imports.join(BUILD_TRANSACTION).join("update.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(retained.batch_id, batch.batch_id);
        assert_eq!(retained.sha256, batch.sha256);
        assert_eq!(
            fs::read(imports.join(BUILD_TRANSACTION).join("batch.xml")).unwrap(),
            if stage_failure {
                &xml.as_bytes()[..5]
            } else {
                xml.as_bytes()
            }
        );
        assert!(!target.is_file());
        assert_eq!(
            require_settled(&imports),
            Err(ImportPublicationCode::BuildRecoveryRequired)
        );
        let server = Server::new(crate::agent::Settings {
            endpoint: bridge_tally_transport::TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: 9,
            },
            data_dir: directory.path().into(),
            max_rows: 10,
            max_bytes: 256,
            redaction: crate::agent::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        assert_eq!(
            server.lock_import_admission().err(),
            Some("import_publication_recovery_required".into())
        );
        let Ok(Persisted::Incomplete(code)) = result else {
            panic!("not incomplete: {result:?}")
        };
        let mut wire = Vec::new();
        crate::agent::agent_protocol::finish_response(
            &server,
            &mut wire,
            json!(1),
            Ok(
                json!({"isError":true,"content":[],"structuredContent":{"result":{
                "batch_id":retained.batch_id,"error":{"code":code.as_str()}}}}),
            ),
            None,
            Some(retained.batch_id.clone()),
            true,
        )
        .await
        .unwrap();
        let framed: Value = serde_json::from_slice(&wire).unwrap();
        assert_eq!(framed["error"]["message"], code.as_str());
        assert_eq!(framed["error"]["data"]["batch_id"], retained.batch_id);
        assert!(wire.len() <= 256);
    }
}

#[test]
fn interruption_after_xml_publication_keeps_admission_blocked() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path().join("imports");
    fs::create_dir(&imports).unwrap();
    // No error handler runs, modeling the observable files after interruption
    // between publishing the complete XML and appending its ledger line.
    let interrupted = std::panic::catch_unwind(|| {
        let _ = persist_build(&imports, &line(), b"<complete-batch/>", || {
            panic!("injected interruption before append")
        });
    });
    assert!(interrupted.is_err());
    assert_eq!(
        fs::read(imports.join("batch-proof.xml")).unwrap(),
        b"<complete-batch/>"
    );
    let server = Server::new(crate::agent::Settings {
        endpoint: bridge_tally_transport::TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 256,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    assert_eq!(
        server.lock_import_admission().err(),
        Some("import_publication_recovery_required".into())
    );
    assert_eq!(
        server.lock_import_admission_shared().err(),
        Some("import_publication_recovery_required".into())
    );
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
}

fn server_at(data_dir: &Path) -> Server {
    Server::new(crate::agent::Settings {
        endpoint: bridge_tally_transport::TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: data_dir.to_path_buf(),
        max_rows: 10,
        max_bytes: 256,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

#[test]
fn a_committed_build_stays_built_when_its_folder_cannot_be_removed() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path().join("imports");
    fs::create_dir(&imports).unwrap();
    // The measured case: the journal holds the batch and the removal emptied
    // the folder but failed on the folder itself.
    let result = persist_build_with_stage(
        &imports,
        &line(),
        b"<committed/>",
        || Ok(()),
        write_private,
        |folder| {
            fs::remove_file(folder.join("update.json")).unwrap();
            Err("os error 32".into())
        },
    );
    assert_eq!(
        result,
        Ok(Persisted::Built {
            folder_left: Some("os error 32".into())
        })
    );
    assert_eq!(
        fs::read(imports.join("batch-proof.xml")).unwrap(),
        b"<committed/>"
    );
    assert!(imports.join(BUILD_TRANSACTION).is_dir());
    // The next build is admitted, and clears the folder at admission.
    let server = server_at(directory.path());
    let admission = server.lock_import_admission().unwrap();
    assert!(!imports.join(BUILD_TRANSACTION).exists());
    assert_eq!(
        persist_build(&imports, &line(), b"<next/>", || Ok(())),
        Ok(Persisted::Built { folder_left: None })
    );
    drop(admission);
}

#[test]
fn a_committed_build_with_its_record_still_in_the_folder_stays_built_and_blocks() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let result = persist_build_with_stage(
        imports,
        &line(),
        b"<committed/>",
        || Ok(()),
        write_private,
        |_| Err("os error 5".into()),
    );
    assert_eq!(
        result,
        Ok(Persisted::Built {
            folder_left: Some("os error 5".into())
        })
    );
    assert_eq!(
        require_settled(imports),
        Err(ImportPublicationCode::BuildRecoveryRequired)
    );
    assert!(imports
        .join(BUILD_TRANSACTION)
        .join("update.json")
        .is_file());
}

#[test]
fn a_rolled_back_build_whose_folder_stays_keeps_its_recovery_id_and_settles_once_empty() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let result = persist_build_with_stage(
        imports,
        &line(),
        b"<uncommitted/>",
        || Err(ImportLedgerCode::Unavailable.into()),
        write_private,
        |folder| {
            fs::remove_file(folder.join("update.json")).unwrap();
            Err("os error 32".into())
        },
    );
    assert_eq!(
        result,
        Ok(Persisted::Incomplete(
            ImportPublicationCode::BuildRecoveryRequired.into()
        ))
    );
    assert!(!imports.join("batch-proof.xml").exists());
    assert_eq!(require_settled(imports), Ok(()));
}

#[test]
fn admission_clears_only_an_empty_transaction_folder() {
    for (name, typed, code) in [
        (
            TRANSACTION,
            ImportPublicationCode::ProofRecoveryRequired,
            "proof_publication_recovery_required",
        ),
        (
            BUILD_TRANSACTION,
            ImportPublicationCode::BuildRecoveryRequired,
            "import_publication_recovery_required",
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let imports = directory.path().join("imports");
        fs::create_dir(&imports).unwrap();
        let folder = imports.join(name);
        // A stop just after creating it: nothing was published.
        create_transaction(&folder).unwrap();
        let server = server_at(directory.path());
        drop(server.lock_import_admission_shared().unwrap());
        assert!(!folder.exists(), "{name}");
        // Anything in it, even an empty file, keeps the marker and refuses.
        create_transaction(&folder).unwrap();
        fs::write(folder.join("update.json"), b"").unwrap();
        assert_eq!(require_settled(&imports), Err(typed));
        assert_eq!(
            server.lock_import_admission_shared().err(),
            Some(code.into())
        );
        assert!(folder.join("update.json").is_file());
        // A file of that name is not a folder to clear.
        fs::remove_dir_all(&folder).unwrap();
        fs::write(&folder, b"").unwrap();
        assert_eq!(require_settled(&imports), Err(typed));
        assert!(folder.is_file());
    }
}

#[cfg(unix)]
#[test]
fn admission_does_not_clear_a_link_at_a_transaction_name() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let target = imports.join("elsewhere");
    fs::create_dir(&target).unwrap();
    std::os::unix::fs::symlink(&target, imports.join(BUILD_TRANSACTION)).unwrap();
    assert_eq!(
        require_settled(imports),
        Err(ImportPublicationCode::BuildRecoveryRequired)
    );
    assert!(target.is_dir());
}

#[test]
fn a_plain_rmdir_follows_a_failed_removal_and_only_an_empty_folder_goes() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("transaction");
    let refused = |_: &Path| Err(std::io::Error::from_raw_os_error(32));
    fs::create_dir(&folder).unwrap();
    assert_eq!(clear_transaction(&folder, refused), Ok(()));
    assert!(!folder.exists());
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("update.json"), b"{}").unwrap();
    assert_eq!(
        clear_transaction(&folder, refused),
        Err("os error 32".into())
    );
    assert!(folder.join("update.json").is_file());
}

#[test]
fn os_cause_names_the_number_or_the_kind_and_no_text() {
    assert_eq!(
        os_cause(&std::io::Error::from_raw_os_error(32)),
        "os error 32"
    );
    assert_eq!(
        os_cause(&std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "imports under a home folder"
        )),
        "PermissionDenied"
    );
}

/// Every file under `directory`, by name: its bytes and its identity on the
/// volume, so a file replaced by one with the same bytes still reads as changed.
fn files(directory: &Path) -> BTreeMap<String, (Vec<u8>, u64)> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_file() {
            continue;
        }
        let identity = crate::local_files::file::file_identity(&entry.path());
        found.insert(
            entry.file_name().into_string().unwrap(),
            (fs::read(entry.path()).unwrap(), identity),
        );
    }
    found
}

/// Every file of `before` is still there, the same file with the same bytes;
/// a journal (`.jsonl`) may only have grown, its earlier bytes kept as they were.
fn assert_kept(before: &BTreeMap<String, (Vec<u8>, u64)>, directory: &Path) {
    let after = files(directory);
    for (name, (bytes, identity)) in before {
        let (now, now_identity) = after
            .get(name)
            .unwrap_or_else(|| panic!("{name} was removed"));
        assert_eq!(now_identity, identity, "{name} was replaced");
        if name.ends_with(".jsonl") {
            assert!(now.starts_with(bytes), "{name} lost earlier bytes");
        } else {
            assert_eq!(now, bytes, "{name} was rewritten");
        }
    }
}

fn publish(imports: &Path, ledger: &Path, json: &[u8]) -> Result<ledger::ProofName, FailureCode> {
    publish_proofs(
        imports,
        &line(),
        json,
        b"markdown",
        |record| {
            append_private_import_ledger(
                ledger,
                format!("{}\n", serde_json::to_string(record).unwrap()).as_bytes(),
                set_private_file,
            )
        },
        |_| Ok(()),
    )
}

#[test]
fn two_publications_keep_both_proofs_and_the_journal_names_each() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let ledger = imports.join("ledger.jsonl");
    fs::write(imports.join("batch-proof.proof.json"), b"legacy JSON").unwrap();
    fs::write(imports.join("batch-proof.proof.md"), b"legacy Markdown").unwrap();
    let first = publish(imports, &ledger, b"first JSON").unwrap();
    let kept = files(imports);
    // A later millisecond, so the order of the names is the order saved.
    std::thread::sleep(std::time::Duration::from_millis(2));
    let second = publish(imports, &ledger, b"second JSON").unwrap();
    assert_ne!(first, second);
    assert_kept(&kept, imports);
    for (name, json) in [(&first, &b"first JSON"[..]), (&second, b"second JSON")] {
        assert_eq!(
            fs::read(imports.join(name.json_file("batch-proof"))).unwrap(),
            json
        );
        assert_eq!(
            fs::read(imports.join(name.markdown_file("batch-proof"))).unwrap(),
            b"markdown"
        );
        assert_eq!(name.sha256(), sha256_hex(json));
    }
    let records = fs::read_to_string(&ledger).unwrap();
    let proofs = records
        .lines()
        .map(|record| serde_json::from_str::<Value>(record).unwrap()["proof"].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        proofs,
        [
            json!(String::from(first.clone())),
            json!(String::from(second.clone()))
        ]
    );
    // The names sort in the order the proofs were saved.
    assert!(first.json_file("batch-proof") < second.json_file("batch-proof"));
    assert_eq!(require_settled(imports), Ok(()));
}

#[test]
fn a_failure_at_any_step_keeps_every_earlier_file_and_blocks_nothing() {
    for fail_at in [
        PublicationStep::WriteJson,
        PublicationStep::WriteMarkdown,
        PublicationStep::MarkAppend,
        PublicationStep::AppendStatus,
    ] {
        let directory = tempfile::tempdir().unwrap();
        let imports = directory.path();
        let ledger = imports.join("ledger.jsonl");
        fs::write(imports.join("batch-proof.proof.json"), b"legacy JSON").unwrap();
        publish(imports, &ledger, b"earlier JSON").unwrap();
        let kept = files(imports);
        let result = publish_proofs(
            imports,
            &line(),
            b"next JSON",
            b"next Markdown",
            |_| panic!("the status must not be appended"),
            |step| {
                if step == fail_at {
                    Err(ImportFileCode::JournalWriteFailed.into())
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(
            result,
            Err(ImportFileCode::JournalWriteFailed.into()),
            "{fail_at:?}"
        );
        assert_kept(&kept, imports);
        assert_eq!(fs::read(&ledger).unwrap(), kept["ledger.jsonl"].0);
        assert_eq!(require_settled(imports), Ok(()), "{fail_at:?}");
        // The next publication is admitted and becomes current.
        publish(imports, &ledger, b"later JSON").unwrap();
    }
}

/// A stop of the process at any step, as against a failure the call
/// handles: nothing it found is changed, the earlier proof stays current, and
/// only a stop inside the marked append blocks admission, as a stop there did
/// before (#911). A stop after the record is whole but before the marker is
/// removed blocks too, with the new proof already current: a person removes
/// the marker after checking the journal.
#[test]
fn a_stop_at_any_step_keeps_every_earlier_file_and_blocks_only_inside_the_append() {
    for (stop_at, blocks) in [
        (Some(PublicationStep::WriteJson), false),
        (Some(PublicationStep::WriteMarkdown), false),
        (Some(PublicationStep::MarkAppend), false),
        (Some(PublicationStep::AppendStatus), true),
        (None, true),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let imports = directory.path();
        let ledger = imports.join("ledger.jsonl");
        let earlier = publish(imports, &ledger, b"earlier JSON").unwrap();
        let kept = files(imports);
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            publish_proofs(
                imports,
                &line(),
                b"next JSON",
                b"next Markdown",
                |record| {
                    append_private_import_ledger(
                        &ledger,
                        format!("{}\n", serde_json::to_string(record).unwrap()).as_bytes(),
                        set_private_file,
                    )?;
                    panic!("stopped after the append")
                },
                |step| {
                    if Some(step) == stop_at {
                        panic!("stopped at {step:?}")
                    }
                    Ok(())
                },
            )
        }));
        assert!(stopped.is_err(), "{stop_at:?}");
        assert_kept(&kept, imports);
        let records = fs::read_to_string(&ledger).unwrap();
        let last: Value = serde_json::from_str(records.lines().last().unwrap()).unwrap();
        if stop_at.is_some() {
            assert_eq!(
                last["proof"],
                json!(String::from(earlier.clone())),
                "{stop_at:?}"
            );
        } else {
            assert_ne!(last["proof"], json!(String::from(earlier.clone())));
        }
        assert_eq!(require_settled(imports).is_err(), blocks, "{stop_at:?}");
    }
}

#[test]
fn a_whole_proof_record_stays_published_when_its_folder_cannot_be_removed() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let ledger = imports.join("ledger.jsonl");
    let name = publish_proofs_syncing(
        imports,
        &line(),
        b"next JSON",
        b"next Markdown",
        |record| {
            append_private_import_ledger(
                &ledger,
                format!("{}\n", serde_json::to_string(record).unwrap()).as_bytes(),
                set_private_file,
            )
        },
        |_| Ok(()),
        (sync_directory, |folder: &Path| {
            fs::remove_file(folder.join("update.json")).unwrap();
            Err("os error 32".into())
        }),
    )
    .unwrap();
    let last: Value =
        serde_json::from_str(fs::read_to_string(&ledger).unwrap().lines().last().unwrap()).unwrap();
    assert_eq!(last["proof"], json!(String::from(name)));
    assert!(imports.join(TRANSACTION).is_dir());
    assert_eq!(require_settled(imports), Ok(()));
    assert!(!imports.join(TRANSACTION).exists());
}

#[test]
fn a_failed_append_that_was_rolled_back_leaves_the_journal_and_blocks_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let ledger = imports.join("ledger.jsonl");
    fs::write(&ledger, b"previous status\n").unwrap();
    let result = publish_proofs(
        imports,
        &line(),
        b"next JSON",
        b"next Markdown",
        |_| Err(ImportLedgerCode::Unavailable.into()),
        |_| Ok(()),
    );
    assert_eq!(result, Err(ImportLedgerCode::Unavailable.into()));
    assert_eq!(fs::read(&ledger).unwrap(), b"previous status\n");
    assert_eq!(require_settled(imports), Ok(()));
}

#[test]
fn an_append_of_unknown_outcome_keeps_its_marker_and_blocks_import_admission() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path().join("imports");
    fs::create_dir(&imports).unwrap();
    let result = publish_proofs(
        &imports,
        &line(),
        b"next JSON",
        b"next Markdown",
        |_| Err(ImportFileCode::JournalRollbackFailed.into()),
        |_| Ok(()),
    );
    assert_eq!(
        result,
        Err(ImportPublicationCode::ProofRollbackFailed.into())
    );
    let record: Value =
        serde_json::from_slice(&fs::read(imports.join(TRANSACTION).join("update.json")).unwrap())
            .unwrap();
    assert_eq!(record["batch_id"], "batch-proof");
    assert!(record["proof"].is_string());
    let server = Server::new(crate::agent::Settings {
        endpoint: bridge_tally_transport::TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    assert_eq!(
        server.lock_import_admission().err(),
        Some("proof_publication_recovery_required".into())
    );
    assert_eq!(
        server.lock_import_admission_shared().err(),
        Some("proof_publication_recovery_required".into())
    );
}

#[test]
fn an_older_builds_interrupted_publication_still_blocks_and_is_never_touched() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    fs::create_dir(imports.join(TRANSACTION)).unwrap();
    fs::write(
        imports.join(TRANSACTION).join("previous.json"),
        b"older proof",
    )
    .unwrap();
    assert_eq!(
        require_settled(imports),
        Err(ImportPublicationCode::ProofRecoveryRequired)
    );
    let result = publish(imports, &imports.join("ledger.jsonl"), b"next JSON");
    assert_eq!(
        result,
        Err(ImportPublicationCode::ProofRecoveryRequired.into())
    );
    assert_eq!(
        fs::read(imports.join(TRANSACTION).join("previous.json")).unwrap(),
        b"older proof"
    );
}

#[test]
fn a_proof_name_never_takes_a_file_already_there() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("taken.json");
    fs::write(&path, b"other bytes").unwrap();
    let kept = files(directory.path());
    assert_eq!(
        write_new_file(&path, b"proof bytes"),
        Err(ImportPublicationCode::ProofFailed.into())
    );
    assert_kept(&kept, directory.path());
    // The same bytes are the same proof: accepted, and still not rewritten.
    assert_eq!(write_new_file(&path, b"other bytes"), Ok(()));
    assert_kept(&kept, directory.path());
}

#[test]
fn a_record_written_once_is_whole_alone_and_never_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("batch.masters_verdict.json");
    assert_eq!(write_record_once(&path, b"first"), Ok(()));
    let kept = files(directory.path());
    assert_eq!(kept.len(), 1, "the stage is gone");
    assert!(crate::local_files::file::open_local_file(&path, false).is_ok());
    assert_eq!(write_record_once(&path, b"second"), Err(RecordOnce::Exists));
    assert_kept(&kept, directory.path());
    assert_eq!(files(directory.path()).len(), 1);
}

#[test]
fn a_proof_name_parses_only_its_own_shape() {
    let name = ledger::ProofName::of(b"proof", Utc::now());
    let text = String::from(name.clone());
    assert_eq!(ledger::ProofName::try_from(text.clone()), Ok(name));
    for bad in [
        String::new(),
        text.replace('T', "t"),
        text.replace('Z', "z"),
        format!("{text}0"),
        format!("../{text}"),
        text.to_uppercase(),
        text.replacen('.', "/", 1),
        format!("{}.{}", &text[..19], "0".repeat(63)),
        // A letter in place of a digit, at each end of the date and of the time.
        format!("a{}", &text[1..]),
        format!("{}a{}", &text[..7], &text[8..]),
        format!("{}a{}", &text[..9], &text[10..]),
        format!("{}a{}", &text[..17], &text[18..]),
    ] {
        assert!(ledger::ProofName::try_from(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn ledger_permissions_failure_precedes_all_appends() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ledger.jsonl");
    fs::write(&path, b"previous\n").unwrap();
    let result = append_private_import_ledger(&path, b"next\n", |_| {
        Err(ImportFileCode::FilePermissionsFailed)
    });
    assert_eq!(result, Err(ImportFileCode::FilePermissionsFailed.into()));
    assert_eq!(fs::read(&path).unwrap(), b"previous\n");
    append_private_import_ledger(&path, b"next\n", set_private_file).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"previous\nnext\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

fn injected() -> std::io::Result<()> {
    Err(std::io::Error::other("injected directory sync failure"))
}

/// A directory sync that records the directories it was asked to sync.
fn recording(
    calls: &std::cell::RefCell<Vec<PathBuf>>,
    result: std::io::Result<()>,
) -> impl FnOnce(&Path) -> std::io::Result<()> + '_ {
    move |directory: &Path| {
        calls.borrow_mut().push(directory.to_path_buf());
        result
    }
}

#[test]
fn a_journal_created_by_an_append_is_refused_when_its_directory_cannot_be_synced() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ledger.jsonl");
    let calls = std::cell::RefCell::new(Vec::new());
    let refused = append_private_import_ledger_syncing(
        &path,
        b"first\n",
        set_private_file,
        recording(&calls, injected()),
    );
    assert_eq!(refused, Err(ImportLedgerCode::Unavailable.into()));
    assert_eq!(*calls.borrow(), [directory.path().to_path_buf()]);
    // No half state: the record is cut back out, and the file is empty.
    assert_eq!(fs::read(&path).unwrap(), b"");
    // The file now exists and is empty; the next append syncs again.
    append_private_import_ledger_syncing(
        &path,
        b"first\n",
        set_private_file,
        recording(&calls, Ok(())),
    )
    .unwrap();
    assert_eq!(calls.borrow().len(), 2);
    assert_eq!(fs::read(&path).unwrap(), b"first\n");
}

#[test]
fn only_an_append_to_an_empty_or_new_journal_syncs_the_directory() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ledger.jsonl");
    let calls = std::cell::RefCell::new(Vec::new());
    let append = |bytes: &[u8]| {
        append_private_import_ledger_syncing(
            &path,
            bytes,
            set_private_file,
            recording(&calls, Ok(())),
        )
    };
    // A new file syncs.
    append(b"one\n").unwrap();
    assert_eq!(calls.borrow().len(), 1);
    // A non-empty journal does not, once or twice.
    append(b"two\n").unwrap();
    append(b"three\n").unwrap();
    assert_eq!(calls.borrow().len(), 1);
    // An existing file that is empty does.
    let empty = directory.path().join("empty.jsonl");
    fs::write(&empty, b"").unwrap();
    append_private_import_ledger_syncing(
        &empty,
        b"one\n",
        set_private_file,
        recording(&calls, Ok(())),
    )
    .unwrap();
    assert_eq!(calls.borrow().len(), 2);
    assert_eq!(fs::read(&path).unwrap(), b"one\ntwo\nthree\n");
}

#[test]
fn a_failed_directory_sync_whose_rollback_fails_is_reported_as_such() {
    struct Writer {
        bytes: Vec<u8>,
    }
    impl ImportLedgerWriter for Writer {
        fn length(&mut self) -> std::io::Result<u64> {
            Ok(self.bytes.len() as u64)
        }
        fn append(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.bytes.extend_from_slice(bytes);
            Ok(())
        }
        fn sync(&mut self) -> std::io::Result<()> {
            Ok(())
        }
        fn sync_entry(&mut self) -> std::io::Result<()> {
            injected()
        }
        fn truncate(&mut self, _: u64) -> std::io::Result<()> {
            Err(std::io::Error::other("cannot truncate"))
        }
    }
    let mut writer = Writer { bytes: Vec::new() };
    assert_eq!(
        append_import_ledger_bytes(&mut writer, b"x\n"),
        Err(ImportFileCode::JournalRollbackFailed.into())
    );
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_opened_reports_its_error() {
    let directory = tempfile::tempdir().unwrap();
    assert!(sync_directory(directory.path()).is_ok());
    assert!(sync_directory(&directory.path().join("absent")).is_err());
}

#[test]
fn a_record_placed_whole_but_not_known_durable_reports_failure_and_a_retry_finds_it() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("record.json");
    assert_eq!(
        write_record_once_syncing(&path, b"whole", |_: &Path| injected()),
        Err(RecordOnce::Failed)
    );
    assert_eq!(fs::read(&path).unwrap(), b"whole");
    assert_eq!(write_record_once(&path, b"whole"), Err(RecordOnce::Exists));
    // Nothing is left staged beside it.
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn a_proof_pair_whose_directory_cannot_be_synced_is_refused_before_any_record_names_it() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let appended = std::cell::Cell::new(false);
    let result = publish_proofs_syncing(
        imports,
        &line(),
        b"{}",
        b"markdown",
        |_| {
            appended.set(true);
            Ok(())
        },
        |_| Ok(()),
        (|_: &Path| injected(), clear_transaction_folder),
    );
    assert_eq!(result, Err(ImportAckCode::ImportFileWriteFailed.into()));
    assert!(!appended.get());
    assert!(!imports.join(TRANSACTION).exists());
}

/// A directory the process can write to and enter but not open for reading, so
/// `File::open(dir)` (what a directory sync does) is refused. The mode is
/// restored on drop so the temporary directory can be removed.
#[cfg(unix)]
struct WriteOnlyDirectory(PathBuf);

#[cfg(unix)]
impl WriteOnlyDirectory {
    fn new(path: &Path) -> Self {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o300)).unwrap();
        assert!(
            fs::File::open(path).is_err(),
            "the directory must refuse a read open (a process with root rights cannot run this test)"
        );
        Self(path.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for WriteOnlyDirectory {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
    }
}

#[cfg(unix)]
#[test]
fn the_real_journal_append_refuses_when_its_directory_cannot_be_synced() {
    let directory = tempfile::tempdir().unwrap();
    let _guard = WriteOnlyDirectory::new(directory.path());
    let path = directory.path().join("ledger.jsonl");
    assert_eq!(
        append_private_import_ledger(&path, b"first\n", set_private_file),
        Err(ImportLedgerCode::Unavailable.into())
    );
    assert_eq!(fs::read(&path).unwrap(), b"");
}

#[cfg(unix)]
#[test]
fn the_real_proof_publication_refuses_when_its_directory_cannot_be_synced() {
    let directory = tempfile::tempdir().unwrap();
    let _guard = WriteOnlyDirectory::new(directory.path());
    let appended = std::cell::Cell::new(false);
    let result = publish_proofs(
        directory.path(),
        &line(),
        b"{}",
        b"markdown",
        |_| {
            appended.set(true);
            Ok(())
        },
        |_| Ok(()),
    );
    assert_eq!(result, Err(ImportAckCode::ImportFileWriteFailed.into()));
    assert!(!appended.get());
}

#[cfg(unix)]
#[test]
fn the_real_record_write_reports_failure_when_its_directory_cannot_be_synced() {
    let directory = tempfile::tempdir().unwrap();
    let _guard = WriteOnlyDirectory::new(directory.path());
    let path = directory.path().join("record.json");
    assert_eq!(write_record_once(&path, b"whole"), Err(RecordOnce::Failed));
    assert_eq!(fs::read(&path).unwrap(), b"whole");
}

// The tests below hold what the mutation record for this module found no test
// holding (#2058).

/// A marker name whose state cannot be read refuses, as one that stands does:
/// only a name known to hold nothing is passed. A path under a file reads as
/// not a directory on Unix; Windows reports it as a path not found.
#[cfg(unix)]
#[test]
fn a_marker_name_whose_state_cannot_be_read_refuses() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path().join("imports");
    fs::write(&imports, b"not a folder").unwrap();
    assert_eq!(
        require_settled(&imports),
        Err(ImportPublicationCode::ProofRecoveryRequired)
    );
}

#[cfg(unix)]
#[test]
fn a_link_at_a_marker_name_refuses_even_when_it_leads_nowhere() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    std::os::unix::fs::symlink(imports.join("gone"), imports.join(TRANSACTION)).unwrap();
    assert_eq!(
        require_settled(imports),
        Err(ImportPublicationCode::ProofRecoveryRequired)
    );
    assert!(fs::symlink_metadata(imports.join(TRANSACTION)).is_ok());
}

#[cfg(unix)]
#[test]
fn a_transaction_folder_is_open_to_its_owner_alone() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join(BUILD_TRANSACTION);
    create_transaction(&folder).unwrap();
    assert_eq!(
        fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

/// A folder the failed removal took with it is gone, which is what the
/// removal was for.
#[test]
fn a_folder_gone_when_the_removal_fails_counts_as_removed() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("transaction");
    fs::create_dir(&folder).unwrap();
    assert_eq!(
        clear_transaction(&folder, |folder: &Path| {
            fs::remove_dir(folder).unwrap();
            Err(std::io::Error::from_raw_os_error(32))
        }),
        Ok(())
    );
}

/// A build that finds its marker already there publishes nothing and leaves
/// the marker as it was: what it holds is another publication's.
#[test]
fn a_build_finding_its_marker_already_there_refuses_and_leaves_it() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path().join("imports");
    fs::create_dir(&imports).unwrap();
    let marker = imports.join(BUILD_TRANSACTION);
    fs::create_dir(&marker).unwrap();
    fs::write(marker.join("update.json"), b"earlier").unwrap();
    let result = persist_build_with_stage(
        &imports,
        &line(),
        b"<next/>",
        || Ok(()),
        write_private,
        clear_transaction_folder,
    );
    assert_eq!(
        result,
        Err(ImportPublicationCode::BuildRecoveryRequired.into())
    );
    assert_eq!(fs::read(marker.join("update.json")).unwrap(), b"earlier");
    assert!(!imports.join("batch-proof.xml").exists());
}

/// A failed append whose marker could not be removed reports the recovery,
/// not the append's own error: the marker still blocks admission.
#[test]
fn a_failed_proof_append_whose_marker_stays_reports_the_recovery() {
    let directory = tempfile::tempdir().unwrap();
    let imports = directory.path();
    let result = publish_proofs_syncing(
        imports,
        &line(),
        b"JSON",
        b"Markdown",
        |_| Err(ImportFileCode::JournalWriteFailed.into()),
        |_| Ok(()),
        (sync_directory, |_: &Path| Err("os error 32".into())),
    );
    assert_eq!(
        result,
        Err(ImportPublicationCode::ProofRecoveryRequired.into())
    );
    assert!(imports.join(TRANSACTION).join("update.json").is_file());
}

/// A proof file that cannot be created at all is a write failure, never read
/// as a proof already saved.
#[test]
fn a_proof_file_that_cannot_be_created_is_a_write_failure() {
    let directory = tempfile::tempdir().unwrap();
    assert_eq!(
        write_new_file(&directory.path().join("missing").join("proof.json"), b"{}"),
        Err(ImportAckCode::ImportFileWriteFailed.into())
    );
}
