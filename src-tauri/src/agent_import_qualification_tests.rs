//! New file generation is limited to the voucher shape qualified live.
use super::*;

#[test]
fn the_admitted_schema_offers_exactly_the_qualified_voucher_types() {
    // The schema enum is generated from the same list the build gate reads, so
    // an offered type and an admitted type cannot drift apart.
    assert_eq!(
        voucher_input_schema()["properties"]["vouchers"]["items"]["properties"]["voucher_type"]
            ["enum"],
        json!(["Journal", "Payment", "Receipt", "Contra", "Sales"])
    );
    assert_eq!(
        serde_json::to_value(LIVE_QUALIFIED_VOUCHER_TYPES).unwrap(),
        json!(["Journal", "Payment", "Receipt", "Contra", "Sales"])
    );
}

#[test]
fn the_published_rules_name_every_qualified_type_and_claim_no_other() {
    // voucher_schema is where an agent reads the contract, and its prose sits
    // beside the generated enum rather than in it. That is exactly how it went
    // stale once: the enum widened and the sentence still said "only Journal".
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(super::super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().into(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let published = server.voucher_schema().payload;
    let prose = format!(
        "{}{}",
        published["result"]["rules"], published["result"]["limits"]
    );
    for voucher_type in LIVE_QUALIFIED_VOUCHER_TYPES {
        assert!(
            prose.contains(voucher_type.as_str()),
            "the rules name {}",
            voucher_type.as_str()
        );
    }
    assert!(!prose.contains("only Journal"));
    assert!(!prose.contains("Journal is the only"));
    // The schema returned alongside the prose is the one the build gate reads.
    assert_eq!(published["result"]["schema"], voucher_input_schema());
}

#[test]
fn a_voucher_type_outside_the_qualified_list_is_refused() {
    // The gate exercised against a narrowed list, one type at a time. It is
    // what refuses a type added ahead of its evidence (Sales until #2162), and it
    // runs before the first live request of a build.
    let vouchers = admitted_payload().vouchers;
    assert_eq!(
        refuse_unqualified_types(&vouchers, LIVE_QUALIFIED_VOUCHER_TYPES),
        Ok(())
    );
    for unqualified in [
        VoucherType::Payment,
        VoucherType::Receipt,
        VoucherType::Contra,
        VoucherType::Sales,
    ] {
        let qualified = LIVE_QUALIFIED_VOUCHER_TYPES
            .iter()
            .filter(|candidate| **candidate != unqualified)
            .cloned()
            .collect::<Vec<_>>();
        let mut input = admitted_payload();
        input.vouchers[0].voucher_type = VoucherType::Journal;
        input.vouchers[1].voucher_type = unqualified;
        assert_eq!(
            refuse_unqualified_types(&input.vouchers, &qualified),
            Err(ImportPayloadCode::VoucherTypeUnqualified)
        );
    }
}

#[tokio::test]
async fn an_unshaped_bank_voucher_is_refused_before_dispatch_or_persistence() {
    // Each payload below is refused on its own shape rule, against a closed
    // port: no live read may be attempted and no local file may appear.
    for (reason, mutate) in [
        (
            "voucher_entry_ledger_repeated",
            Box::new(|voucher: &mut ImportVoucher| {
                let ledger = voucher.entries[0].ledger.clone();
                voucher.entries[1].ledger = ledger;
            }) as Box<dyn Fn(&mut ImportVoucher)>,
        ),
        (
            // A ledger on both sides of a multi-entry voucher.
            "voucher_entry_ledger_repeated",
            Box::new(|voucher: &mut ImportVoucher| {
                let debit = voucher
                    .entries
                    .iter()
                    .find(|entry| entry.side == EntrySide::Dr)
                    .unwrap()
                    .ledger
                    .clone();
                voucher.entries.push(ImportEntry {
                    ledger: debit.clone(),
                    amount: ImportAmount::parse("1.00").unwrap(),
                    side: EntrySide::Cr,
                });
                voucher.entries.push(ImportEntry {
                    ledger: "Rounding Off".into(),
                    amount: ImportAmount::parse("1.00").unwrap(),
                    side: EntrySide::Dr,
                });
            }),
        ),
        (
            "voucher_number_unqualified_for_type",
            Box::new(|voucher: &mut ImportVoucher| {
                voucher.voucher_number = Some("PMT/0001".into());
            }),
        ),
    ] {
        for voucher_type in [
            VoucherType::Payment,
            VoucherType::Receipt,
            VoucherType::Contra,
        ] {
            let directory = tempfile::tempdir().unwrap();
            let server = Server::new(super::super::super::Settings {
                endpoint: TallyEndpointConfig {
                    host: "127.0.0.1".into(),
                    port: 9,
                },
                data_dir: directory.path().into(),
                max_rows: 10,
                max_bytes: 200_000,
                redaction: super::super::super::Redaction::None,
                import_enabled: true,
                posting: crate::agent::Posting::Off,
                master_writes_enabled: false,
                audit_enabled: false,
            });
            let mut input = admitted_payload();
            input.vouchers.truncate(1);
            input.vouchers[0].voucher_type = voucher_type.clone();
            input.vouchers[0].voucher_number = None;
            mutate(&mut input.vouchers[0]);
            let error = server
                .build_import_xml(&serde_json::to_value(input).unwrap())
                .await
                .err()
                .unwrap();
            assert_eq!(error.code, reason);
            assert!(error.evidence.is_none(), "refusal precedes any source read");
            assert!(!directory.path().join("imports").exists());
            assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
        }
    }
}

#[test]
fn a_journal_keeps_every_shape_freedom_a_bank_voucher_gives_up() {
    // The constraints above are per type, not a new global rule: the Journal
    // file shape qualified in section 9.8 is unchanged by any of them.
    let mut voucher = payload().vouchers.remove(0);
    voucher.voucher_type = VoucherType::Journal;
    voucher.voucher_number = Some("JV/0001".into());
    voucher.entries.push(ImportEntry {
        ledger: "Rounding".into(),
        amount: "1.00".into(),
        side: EntrySide::Dr,
    });
    voucher.entries.push(ImportEntry {
        ledger: "Rounding Off".into(),
        amount: "1.00".into(),
        side: EntrySide::Cr,
    });
    assert_eq!(
        payload_verdict(&ImportPayload {
            company_guid: GUID.into(),
            vouchers: vec![voucher],
            amends_batch_id: None,
        }),
        Ok(())
    );
}

#[test]
fn journal_renderer_preserves_create_remote_identity_with_optional_number() {
    let mut voucher = admitted_captured_payload().vouchers.remove(0);
    for number in [None, Some("CLIENT-42".to_string())] {
        voucher.voucher_number = number.clone();
        let xml = render_import_xml(
            &crate::synthetic_company_name("Synthetic Book"),
            std::slice::from_ref(&voucher),
            "batch-render",
        );
        assert_eq!(
            xml,
            render_import_xml(
                &crate::synthetic_company_name("Synthetic Book"),
                std::slice::from_ref(&voucher),
                "batch-render"
            )
        );
        let mut reader = quick_xml::Reader::from_str(&xml);
        let mut vouchers = 0;
        let mut numbers = Vec::new();
        loop {
            match reader.read_event().unwrap() {
                quick_xml::events::Event::Start(tag) if tag.name().as_ref() == "VOUCHER" => {
                    vouchers += 1;
                    let attributes = tag
                        .attributes()
                        .map(|attribute| {
                            let attribute = attribute.unwrap();
                            (
                                attribute.key.as_ref().to_string(),
                                attribute
                                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .unwrap()
                                    .into_owned(),
                            )
                        })
                        .collect::<BTreeMap<_, _>>();
                    assert_eq!(
                        attributes,
                        BTreeMap::from([
                            ("ACTION".into(), "Create".into()),
                            (
                                "REMOTEID".into(),
                                import_identity("batch-render", &voucher.bridge_txn_id).to_string()
                            ),
                            ("VCHTYPE".into(), "Journal".into()),
                            ("OBJVIEW".into(), "Accounting Voucher View".into()),
                        ])
                    );
                }
                quick_xml::events::Event::Start(tag) if tag.name().as_ref() == "VOUCHERNUMBER" => {
                    numbers.push(reader.read_text(tag.name()).unwrap().to_string());
                }
                quick_xml::events::Event::Start(tag) | quick_xml::events::Event::Empty(tag) => {
                    assert!(!matches!(
                        tag.name().as_ref(),
                        "GUID" | "MASTERID" | "REMOTEID"
                    ));
                }
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        assert_eq!(vouchers, 1);
        assert_eq!(numbers, number.into_iter().collect::<Vec<_>>());
    }
}

/// A declared type off the list is refused on every surface: the build before
/// its first request and with nothing written, the schema, and (in the post
/// tests) a saved batch at post. Sales, against the list as it stood before
/// Sales qualified.
#[tokio::test]
async fn a_sales_voucher_off_the_list_is_refused_before_any_request_and_nothing_is_written() {
    assert!(!PRE_SALES_QUALIFIED_VOUCHER_TYPES.contains(&VoucherType::Sales));
    let directory = tempfile::tempdir().unwrap();
    // Port 9 answers nothing: a build that sent a request would fail on the
    // connection, with evidence of the attempt, instead of this refusal.
    let server = Server::new(super::super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().into(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let invoice = |number: &str| {
        json!({"company_guid": GUID, "vouchers": [{
            "bridge_txn_id": "inv-001", "date": "2026-03-10", "voucher_type": "Sales",
            "narration": "Invoice 278", "voucher_number": number,
            "invoice": {"voucher_type_name": "Sales", "place_of_supply": "Rajasthan"},
            "entries": [
                {"ledger": "Customer A", "amount": "11200.00", "side": "Dr"},
                {"ledger": "Sales", "amount": "10000.00", "side": "Cr"},
                {"ledger": "Output CGST", "amount": "600.00", "side": "Cr"},
                {"ledger": "Output SGST", "amount": "600.00", "side": "Cr"}
            ]
        }]})
    };
    // A well-formed invoice, and one with a defect of its own: both are refused
    // as an unqualified type, not for the defect a later check would find.
    for number in ["278", "INV 0042"] {
        let failure = TEST_QUALIFIED_VOUCHER_TYPES
            .scope(
                PRE_SALES_QUALIFIED_VOUCHER_TYPES,
                server.build_import_xml(&invoice(number)),
            )
            .await
            .err()
            .unwrap();
        assert_eq!(failure.code, "import_voucher_type_unqualified", "{number}");
        assert!(failure.evidence.is_none(), "no request reached Tally");
    }
    assert!(!directory.path().join("imports").exists(), "no import file");
    assert!(
        !directory.path().join("agent-import-ledger.jsonl").exists(),
        "no journal line"
    );
    // The schema for that list does not offer the type.
    let schema = schema::voucher_input_schema_for(PRE_SALES_QUALIFIED_VOUCHER_TYPES);
    let offered = &schema["properties"]["vouchers"]["items"]["properties"];
    assert_eq!(
        offered["voucher_type"]["enum"],
        json!(["Journal", "Payment", "Receipt", "Contra"])
    );
    assert!(
        offered.get("invoice").is_none(),
        "no invoice object is described"
    );
    // The refusal says what to do, and does not advise booking it another way.
    let next =
        crate::agent::refusal_remediation("import_voucher_type_unqualified").expect("a next step");
    assert!(next.contains("writes no file"), "{next}");
    assert!(next.contains("is not posted"), "{next}");
    assert!(next.contains("Do not rebuild it as a Journal"), "{next}");
}

/// A Credit Note or Debit Note is not offered and not built: through the tool
/// it is refused as a type not qualified, before any request, and nothing is
/// written. A spelling that is not Tally's reserved name is no voucher type
/// and is refused as input that does not match the schema (#2346).
#[tokio::test]
async fn a_note_through_the_tool_is_refused_before_any_request_and_nothing_is_written() {
    let directory = tempfile::tempdir().unwrap();
    // Port 9 answers nothing: a build that sent a request would fail on the
    // connection instead of this refusal.
    let server = Server::new(super::super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().into(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    for (spelling, code) in [
        ("Credit Note", "import_voucher_type_unqualified"),
        ("Debit Note", "import_voucher_type_unqualified"),
        ("CreditNote", "voucher_schema_invalid"),
        ("DebitNote", "voucher_schema_invalid"),
    ] {
        let args = json!({"company_guid": GUID, "vouchers": [{
            "bridge_txn_id": "note-001", "date": "2026-03-10", "voucher_type": spelling,
            "narration": "Note 1", "voucher_number": "CN-1",
            "invoice": {"voucher_type_name": spelling, "place_of_supply": "Rajasthan"},
            "entries": [
                {"ledger": "Customer A", "amount": "11200.00", "side": "Cr"},
                {"ledger": "Sales", "amount": "10000.00", "side": "Dr"},
                {"ledger": "Output CGST", "amount": "600.00", "side": "Dr"},
                {"ledger": "Output SGST", "amount": "600.00", "side": "Dr"}
            ]
        }]});
        let response = server.call_tool_response("build_import_xml", args).await;
        let response = response.value;
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"], code,
            "{spelling}: {response}"
        );
        assert_eq!(
            response["structuredContent"]["evidence"]["bytes"], 0,
            "{spelling}: nothing read from Tally"
        );
    }
    assert!(!directory.path().join("imports").exists(), "no import file");
    assert!(
        !directory.path().join("agent-import-ledger.jsonl").exists(),
        "no journal line"
    );
}
