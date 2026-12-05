//! New file generation is limited to the voucher shape qualified live.
use super::*;

#[test]
fn the_admitted_schema_offers_exactly_the_qualified_voucher_types() {
    // The schema enum is generated from the same list the build gate reads, so
    // an offered type and an admitted type cannot drift apart.
    assert_eq!(
        voucher_input_schema()["properties"]["vouchers"]["items"]["properties"]["voucher_type"]
            ["enum"],
        json!([
            "Journal",
            "Payment",
            "Receipt",
            "Contra",
            "Sales",
            "Credit Note",
            "Debit Note",
            "Purchase"
        ])
    );
    assert_eq!(
        serde_json::to_value(LIVE_QUALIFIED_VOUCHER_TYPES).unwrap(),
        json!([
            "Journal",
            "Payment",
            "Receipt",
            "Contra",
            "Sales",
            "Credit Note",
            "Debit Note",
            "Purchase"
        ])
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

/// Under the list as it stood before the notes qualified, a Credit Note or
/// Debit Note is refused through the tool as a type not qualified, before any
/// request, and nothing is written. A spelling that is not Tally's reserved
/// name is no voucher type and is refused as input that does not match the
/// schema under any list (#2346).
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
        let response = TEST_QUALIFIED_VOUCHER_TYPES
            .scope(
                PRE_NOTES_QUALIFIED_VOUCHER_TYPES,
                server.call_tool_response("build_import_xml", args),
            )
            .await;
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

/// Test-only: the list with both notes, as the live list held them before
/// Purchase qualified.
const NOTES_QUALIFIED: &[VoucherType] = &[
    VoucherType::Journal,
    VoucherType::Payment,
    VoucherType::Receipt,
    VoucherType::Contra,
    VoucherType::Sales,
    VoucherType::CreditNote,
    VoucherType::DebitNote,
];

/// Every refusal of a note's original invoice, of its e-invoice details and of
/// its voucher reference reaches a caller through the tool as its own code,
/// before any request and with nothing written, under a list that qualifies
/// both notes; a note that passes them goes on to the first read exactly as a
/// Sales invoice does. Under the list before the notes a well-formed note is
/// refused as a type not qualified, and a Sales invoice that names an original
/// invoice is refused for it (#2346).
#[tokio::test]
async fn a_notes_original_invoice_is_judged_through_the_tool_before_any_request() {
    let directory = tempfile::tempdir().unwrap();
    // Port 9 answers nothing: a build that sent a request would fail on the
    // connection instead of these refusals.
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
    // A note of `voucher_type` dated 10 March 2026 against invoice 278 of
    // 1 March: a Credit Note's customer is its credit, a Debit Note's its debit.
    let note = |voucher_type: &str| {
        let (party, other) = if voucher_type == "Credit Note" {
            ("Cr", "Dr")
        } else {
            ("Dr", "Cr")
        };
        json!({"company_guid": GUID, "vouchers": [{
            "bridge_txn_id": "note-001", "date": "2026-03-10", "voucher_type": voucher_type,
            "narration": "Note 1", "voucher_number": "CN-1",
            "invoice": {"voucher_type_name": "Notes Manual", "place_of_supply": "Rajasthan",
                "original_invoice": {"number": "278", "date": "2026-03-01"}},
            "entries": [
                {"ledger": "Customer A", "amount": "11200.00", "side": party},
                {"ledger": "Sales", "amount": "10000.00", "side": other},
                {"ledger": "Output CGST", "amount": "600.00", "side": other},
                {"ledger": "Output SGST", "amount": "600.00", "side": other}
            ]
        }]})
    };
    let sales = || {
        let mut args = note("Sales");
        let invoice = &mut args["vouchers"][0]["invoice"];
        invoice.as_object_mut().unwrap().remove("original_invoice");
        args
    };
    let call = |list: &'static [VoucherType], args: Value| {
        let server = &server;
        async move {
            TEST_QUALIFIED_VOUCHER_TYPES
                .scope(list, server.call_tool_response("build_import_xml", args))
                .await
                .value
        }
    };
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit, &str); 9] = [
        (
            "no original invoice",
            |args| {
                args["vouchers"][0]["invoice"]
                    .as_object_mut()
                    .unwrap()
                    .remove("original_invoice");
            },
            "note_original_invoice_required",
        ),
        (
            "an original dated after the note",
            |args| args["vouchers"][0]["invoice"]["original_invoice"]["date"] = json!("2026-03-11"),
            "note_original_invoice_after_note",
        ),
        (
            "an original of the year before",
            |args| args["vouchers"][0]["invoice"]["original_invoice"]["date"] = json!("2025-03-31"),
            "note_original_invoice_other_year",
        ),
        (
            "e-invoice details",
            |args| {
                args["vouchers"][0]["invoice"]["e_invoice"] = json!({
                    "irn": "c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0",
                    "ack_no": "445566", "ack_date": "2026-03-10"});
            },
            "note_e_invoice_not_supported",
        ),
        (
            "a voucher reference",
            |args| args["vouchers"][0]["reference"] = json!("R-1"),
            "invoice_reference_not_for_sales",
        ),
        (
            "an original number with a space",
            |args| args["vouchers"][0]["invoice"]["original_invoice"]["number"] = json!("INV 278"),
            "voucher_schema_invalid",
        ),
        (
            "an original that is not a date",
            |args| args["vouchers"][0]["invoice"]["original_invoice"]["date"] = json!("2026-02-30"),
            "voucher_schema_invalid",
        ),
        (
            "an original with no date",
            |args| {
                args["vouchers"][0]["invoice"]["original_invoice"]
                    .as_object_mut()
                    .unwrap()
                    .remove("date");
            },
            "voucher_schema_invalid",
        ),
        (
            "an original with a field of its own",
            |args| args["vouchers"][0]["invoice"]["original_invoice"]["party"] = json!("X"),
            "voucher_schema_invalid",
        ),
    ];
    for voucher_type in ["Credit Note", "Debit Note"] {
        for (case, edit, code) in cases {
            let mut args = note(voucher_type);
            edit(&mut args);
            let response = call(NOTES_QUALIFIED, args).await;
            assert_eq!(
                response["structuredContent"]["result"]["error"]["code"], code,
                "{voucher_type}, {case}: {response}"
            );
            // The code's own next step, where it has one, reaches the caller.
            assert_eq!(
                response["structuredContent"]["result"]["error"]["remediation"].as_str(),
                crate::agent::refusal_remediation(code),
                "{voucher_type}, {case}: {response}"
            );
            assert_eq!(
                response["structuredContent"]["evidence"]["bytes"], 0,
                "{voucher_type}, {case}: nothing read from Tally"
            );
            assert!(
                response["structuredContent"]["result"]["error"]["cause"].is_null()
                    && response["structuredContent"]["result"]["error"]["endpoint"].is_null(),
                "{voucher_type}, {case}: no request attempted: {response}"
            );
        }
    }
    // A Sales invoice that names an original invoice is refused for it, under
    // the live list as under the test list.
    let mut named = sales();
    named["vouchers"][0]["invoice"]["original_invoice"] =
        json!({"number": "270", "date": "2026-03-01"});
    for list in [LIVE_QUALIFIED_VOUCHER_TYPES, NOTES_QUALIFIED] {
        let response = call(list, named.clone()).await;
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"],
            "invoice_original_not_for_sales",
            "{response}"
        );
        assert!(
            response["structuredContent"]["result"]["error"]["remediation"]
                .as_str()
                .is_some_and(|step| step.contains("Remove original_invoice")),
            "{response}"
        );
        assert_eq!(response["structuredContent"]["evidence"]["bytes"], 0);
    }
    // A note that passes every check before a read goes on to the first read,
    // where the Sales invoice goes: both fail there on this server alike.
    //
    // A Sales invoice that passes every check before a read is refused at the
    // first read, the import-mode probe, because nothing answers on port 9: a
    // request to the endpoint was attempted and the connection failed, so the
    // error names the endpoint and the cause. A refusal before any request names
    // neither. (The evidence's `request_sha256` is the digest of the tool call's
    // own arguments, present on every response, so it cannot show this.)
    let first_read = call(NOTES_QUALIFIED, sales()).await["structuredContent"].clone();
    assert_eq!(
        first_read["result"]["error"]["code"], "import_mode_probe_failed",
        "{first_read}"
    );
    assert_eq!(
        first_read["result"]["error"]["cause"], "endpoint_unreachable",
        "{first_read}"
    );
    assert_eq!(
        first_read["evidence"]["reason_code"], "import_mode_probe_failed",
        "{first_read}"
    );
    assert_eq!(
        first_read["result"]["error"]["endpoint"], "http://127.0.0.1:9",
        "a request was attempted: {first_read}"
    );
    assert_eq!(first_read["evidence"]["bytes"], 0, "{first_read}");
    let pre_read: Vec<&str> = cases
        .iter()
        .map(|(_, _, code)| *code)
        .chain([
            "invoice_original_not_for_sales",
            "import_voucher_type_unqualified",
        ])
        .collect();
    let first_read = first_read["result"]["error"]["code"].clone();
    assert!(
        first_read
            .as_str()
            .is_some_and(|code| !pre_read.contains(&code)),
        "the first read's code {first_read} is no refusal before a read"
    );
    for voucher_type in ["Credit Note", "Debit Note"] {
        let response = call(NOTES_QUALIFIED, note(voucher_type)).await;
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"], first_read,
            "{voucher_type}: {response}"
        );
        assert_eq!(
            response["structuredContent"]["result"]["error"]["cause"], "endpoint_unreachable",
            "{voucher_type}: a request was attempted: {response}"
        );
        // The same note under the list before the notes is not qualified.
        let response = call(PRE_NOTES_QUALIFIED_VOUCHER_TYPES, note(voucher_type)).await;
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"],
            "import_voucher_type_unqualified",
            "{voucher_type}: {response}"
        );
        assert_eq!(response["structuredContent"]["evidence"]["bytes"], 0);
        assert!(
            response["structuredContent"]["result"]["error"]["cause"].is_null()
                && response["structuredContent"]["result"]["error"]["endpoint"].is_null(),
            "{voucher_type}: no request attempted: {response}"
        );
    }
    assert!(!directory.path().join("imports").exists(), "no import file");
    assert!(
        !directory.path().join("agent-import-ledger.jsonl").exists(),
        "no journal line"
    );
}

/// A Purchase through the tool (#628). Under the list as it stood before
/// Purchase qualified it is refused as a type not qualified, before any request
/// and with nothing written. Under the live list, each refusal of its
/// supplier's bill, its original invoice and its e-invoice details reaches the
/// caller as its own code, with its next step, before any request; a Purchase
/// that passes them goes on to the first read, as a Sales invoice does. The
/// live schema offers the Purchase and its bill date; the schema before
/// Purchase offers neither.
#[tokio::test]
async fn a_purchase_through_the_tool_is_judged_before_any_request_and_unqualified_before_its_list()
{
    let directory = tempfile::tempdir().unwrap();
    // Port 9 answers nothing: a build that sent a request would fail on the
    // connection instead of these refusals.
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
    // A Purchase dated 10 March 2026 recording supplier bill SB/77 of 5 March.
    let purchase = || {
        json!({"company_guid": GUID, "vouchers": [{
            "bridge_txn_id": "pur-001", "date": "2026-03-10", "voucher_type": "Purchase",
            "narration": "Bill SB/77", "voucher_number": "P-1", "reference": "SB/77",
            "invoice": {"voucher_type_name": "Purchase", "place_of_supply": "Rajasthan",
                "supplier_bill_date": "2026-03-05"},
            "entries": [
                {"ledger": "Supplier A", "amount": "11200.00", "side": "Cr"},
                {"ledger": "Purchase", "amount": "10000.00", "side": "Dr"},
                {"ledger": "Input CGST", "amount": "600.00", "side": "Dr"},
                {"ledger": "Input SGST", "amount": "600.00", "side": "Dr"}
            ]
        }]})
    };
    let call = |list: &'static [VoucherType], args: Value| {
        let server = &server;
        async move {
            TEST_QUALIFIED_VOUCHER_TYPES
                .scope(list, server.call_tool_response("build_import_xml", args))
                .await
                .value
        }
    };
    let before_any_request = |response: &Value, code: &str, case: &str| {
        let error = &response["structuredContent"]["result"]["error"];
        assert_eq!(error["code"], code, "{case}: {response}");
        assert_eq!(
            error["remediation"].as_str(),
            crate::agent::refusal_remediation(code),
            "{case}: {response}"
        );
        assert_eq!(
            response["structuredContent"]["evidence"]["bytes"], 0,
            "{case}: nothing read from Tally"
        );
        assert!(
            error["cause"].is_null() && error["endpoint"].is_null(),
            "{case}: no request attempted: {response}"
        );
    };
    // Off the list before Purchase: refused as not qualified, whatever else it
    // carries.
    let mut without_bill = purchase();
    without_bill["vouchers"][0]
        .as_object_mut()
        .unwrap()
        .remove("reference");
    for args in [purchase(), without_bill] {
        let response = call(PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES, args).await;
        before_any_request(
            &response,
            "import_voucher_type_unqualified",
            "list before Purchase",
        );
    }
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit, &str); 7] = [
        (
            "no supplier's bill number",
            |args| {
                args["vouchers"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("reference");
            },
            "purchase_supplier_bill_required",
        ),
        (
            "a bill number of separators only",
            |args| args["vouchers"][0]["reference"] = json!("-/-"),
            "purchase_supplier_bill_invalid",
        ),
        (
            "no bill date",
            |args| {
                args["vouchers"][0]["invoice"]
                    .as_object_mut()
                    .unwrap()
                    .remove("supplier_bill_date");
            },
            "purchase_supplier_bill_date_required",
        ),
        (
            "a bill dated after the Purchase",
            |args| args["vouchers"][0]["invoice"]["supplier_bill_date"] = json!("2026-03-11"),
            "purchase_supplier_bill_after_voucher",
        ),
        (
            "a bill of the year before",
            |args| args["vouchers"][0]["invoice"]["supplier_bill_date"] = json!("2025-03-31"),
            "purchase_supplier_bill_other_year",
        ),
        (
            "an original invoice",
            |args| {
                args["vouchers"][0]["invoice"]["original_invoice"] =
                    json!({"number": "270", "date": "2026-03-01"});
            },
            "purchase_original_invoice_not_supported",
        ),
        (
            "e-invoice details",
            |args| {
                args["vouchers"][0]["invoice"]["e_invoice"] = json!({
                    "irn": "c3d4e5f6a7b8c9d0".repeat(4),
                    "ack_no": "445566", "ack_date": "2026-03-10"});
            },
            "purchase_e_invoice_not_supported",
        ),
    ];
    for (case, edit, code) in cases {
        let mut args = purchase();
        edit(&mut args);
        let response = call(LIVE_QUALIFIED_VOUCHER_TYPES, args).await;
        before_any_request(&response, code, case);
    }
    // A Sales invoice carries no bill date.
    let mut sales = purchase();
    let voucher = &mut sales["vouchers"][0];
    voucher["voucher_type"] = json!("Sales");
    voucher.as_object_mut().unwrap().remove("reference");
    for (index, side) in ["Dr", "Cr", "Cr", "Cr"].into_iter().enumerate() {
        voucher["entries"][index]["side"] = json!(side);
    }
    // Under the live list as under the list before Purchase: the field is read
    // into the invoice detail whatever list stands, and refused on a Sales
    // invoice.
    for list in [
        LIVE_QUALIFIED_VOUCHER_TYPES,
        PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES,
    ] {
        let response = call(list, sales.clone()).await;
        before_any_request(
            &response,
            "invoice_supplier_bill_date_not_for_sales",
            "Sales",
        );
    }
    // A Purchase that passes every check before a read goes on to the first
    // read and fails there on this server, as a Sales invoice does.
    let first_read = call(LIVE_QUALIFIED_VOUCHER_TYPES, purchase()).await;
    let error = &first_read["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "import_mode_probe_failed", "{first_read}");
    assert_eq!(error["cause"], "endpoint_unreachable", "{first_read}");
    assert_eq!(error["endpoint"], "http://127.0.0.1:9", "{first_read}");
    assert!(!directory.path().join("imports").exists(), "no import file");
    assert!(
        !directory.path().join("agent-import-ledger.jsonl").exists(),
        "no journal line"
    );
    // The schema offers a Purchase and its bill date only with the type.
    let before = schema::voucher_input_schema_for(PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES);
    assert!(!before.to_string().contains("Purchase"));
    assert!(!before.to_string().contains("supplier_bill_date"));
    assert_eq!(
        schema::purchase_rule(PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES),
        None
    );
    let with = schema::voucher_input_schema_for(LIVE_QUALIFIED_VOUCHER_TYPES);
    let offered = &with["properties"]["vouchers"]["items"]["properties"];
    assert!(offered["voucher_type"]["enum"]
        .as_array()
        .unwrap()
        .contains(&json!("Purchase")));
    assert_eq!(
        offered["invoice"]["properties"]["supplier_bill_date"]["pattern"],
        json!(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$")
    );
    for prose in [
        offered["voucher_type"]["description"].as_str().unwrap(),
        offered["invoice"]["description"].as_str().unwrap(),
    ] {
        assert!(prose.contains("Purchase"), "{prose}");
    }
    assert!(schema::purchase_rule(LIVE_QUALIFIED_VOUCHER_TYPES)
        .is_some_and(|rule| rule.contains("purchase_supplier_other_state")));
}

/// A Purchase dated 10 March 2026 recording supplier bill SB/77 of 5 March,
/// as `build_import_xml` takes it (#628).
fn purchase_args() -> Value {
    json!({"company_guid": GUID, "vouchers": [{
        "bridge_txn_id": "pur-001", "date": "2026-03-10", "voucher_type": "Purchase",
        "narration": "Bill SB/77", "voucher_number": "P-1", "reference": "SB/77",
        "invoice": {"voucher_type_name": "Purchase", "place_of_supply": "Rajasthan",
            "supplier_bill_date": "2026-03-05"},
        "entries": [
            {"ledger": "Supplier A", "amount": "11200.00", "side": "Cr"},
            {"ledger": "Purchase", "amount": "10000.00", "side": "Dr"},
            {"ledger": "Input CGST", "amount": "600.00", "side": "Dr"},
            {"ledger": "Input SGST", "amount": "600.00", "side": "Dr"}
        ]
    }]})
}

/// A server with posting on whose Tally endpoint, port 9, answers nothing.
fn posting_server_at_port_9(directory: &std::path::Path) -> Server {
    Server::new(super::super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.into(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

/// Under the live list, with no test list in scope, a Purchase is admitted
/// (#628): the gate passes it, and through the tool it goes on to the first
/// read, which fails on a port that answers nothing, and nothing is written.
#[tokio::test]
async fn a_purchase_is_admitted_under_the_live_list() {
    assert!(LIVE_QUALIFIED_VOUCHER_TYPES.contains(&VoucherType::Purchase));
    assert!(qualified_voucher_types().contains(&VoucherType::Purchase));
    let directory = tempfile::tempdir().unwrap();
    let server = posting_server_at_port_9(directory.path());
    let response = server
        .call_tool_response("build_import_xml", purchase_args())
        .await
        .value;
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "import_mode_probe_failed", "{response}");
    assert_eq!(error["cause"], "endpoint_unreachable", "{response}");
    assert!(!directory.path().join("imports").exists(), "no import file");
    assert!(
        !directory.path().join("agent-import-ledger.jsonl").exists(),
        "no journal line"
    );
}

/// Under the list as it stood before Purchase qualified, the same Purchase is
/// refused through the tool as a type not qualified, before any request and
/// with nothing written (#628).
#[tokio::test]
async fn a_purchase_is_refused_under_the_list_before_purchase() {
    assert!(!PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES.contains(&VoucherType::Purchase));
    let directory = tempfile::tempdir().unwrap();
    let server = posting_server_at_port_9(directory.path());
    let response = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(
            PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES,
            server.call_tool_response("build_import_xml", purchase_args()),
        )
        .await
        .value;
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(
        error["code"], "import_voucher_type_unqualified",
        "{response}"
    );
    assert_eq!(response["structuredContent"]["evidence"]["bytes"], 0);
    assert!(
        error["cause"].is_null() && error["endpoint"].is_null(),
        "no request attempted: {response}"
    );
    assert!(!directory.path().join("imports").exists(), "no import file");
    assert!(
        !directory.path().join("agent-import-ledger.jsonl").exists(),
        "no journal line"
    );
}
