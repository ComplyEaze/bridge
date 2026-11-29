//! Payment, Receipt and Contra: the file shape, and the cash/bank leg gate.
//!
//! The masters here are two byte-exact live captures of the same company, so
//! the group semantics under test — reserved identities, a user-created group
//! between a ledger and its predefined ancestor, the control-marked account
//! root — are Tally's own and not this repository's idea of them.
use super::*;
use bridge_tally_protocol::{PartyLedgerMasterFieldObservation, TallyNamedMaster};

/// `n` behind zeros to `width` characters.
fn padn(n: u64, width: usize) -> String {
    format!("{n:0>width$}")
}

/// A 6, then `n` behind zeros, `width` characters in all.
fn p6(n: u64, width: usize) -> String {
    format!("6{n:0>w$}", w = width - 1)
}

fn captured_group_collection() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-party-groups.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .expect("captured native group collection")
}

fn captured_groups() -> Vec<TallyNamedMaster> {
    bridge_tally_protocol::native_outstandings::parse_native_group_snapshot(
        &captured_group_collection(),
        CAPTURED_GUID,
    )
    .expect("captured group rows")
}

fn captured_ledger_parents() -> Vec<(String, Option<String>)> {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    );
    let xml = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .expect("captured native catalogue");
    crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &xml,
        "WR2 Unicode Lab",
        CAPTURED_GUID,
    )
    .expect("captured catalogue rows")
    .parents()
    .map(|(name, parent)| (name.to_string(), parent.map(str::to_string)))
    .collect()
}

fn observed(
    ledgers: &[(String, Option<String>)],
    groups: Vec<TallyNamedMaster>,
) -> ObservedMasters {
    ObservedMasters::new(
        ledgers
            .iter()
            .map(|(name, parent)| (name.as_str(), parent.as_deref())),
        groups,
    )
}

fn under(group: &str) -> Vec<(String, Option<String>)> {
    vec![("Probe Ledger".to_string(), Some(group.to_string()))]
}

/// The 28-group `List of Groups` capture from the licensed 7.1 demo company,
/// and the 88-row ledger capture from that same company. Together they carry
/// real ledgers sitting under real cash and bank groups, which the smaller
/// company used elsewhere in this file does not: its only money ledger is
/// `Cash`. See `fixtures/native/PROVENANCE.md`.
const AARAV_GUID: &str = "bb8ad19e-6aef-4239-a917-87fec0c6215e";

fn captured_demo_groups() -> Vec<TallyNamedMaster> {
    bridge_tally_protocol::native_outstandings::parse_native_group_snapshot(
        include_str!(
            "../crates/bridge-tally-protocol/tests/fixtures/native/group_snapshot_aarav_with_computed_company_guid.xml"
        ),
        AARAV_GUID,
    )
    .expect("captured demo group rows")
}

fn captured_demo_ledger_parents() -> Vec<(String, Option<String>)> {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/native/ledgers_native_aarav.utf16le.xml"
    );
    let xml = bridge_tally_protocol::decode_tally_xml_response_bytes_limited(
        bytes,
        "text/xml; charset=utf-16",
        bridge_tally_protocol::ExpectedTallyTextEncoding::Utf16Le,
        bytes.len(),
    )
    .expect("captured BOM-less UTF-16LE ledger response")
    .text;
    bridge_tally_protocol::parse_native_ledger_source_records_with_evidence(&xml, AARAV_GUID)
        .expect("captured demo ledger rows")
        .records
        .into_iter()
        .map(|source| {
            (
                source.record.name,
                source
                    .record
                    .parent
                    .nonempty_returned_text()
                    .map(str::to_string),
            )
        })
        .collect()
}

#[test]
fn captured_ledgers_under_captured_money_groups_are_established() {
    // Both sides of every edge here are verbatim live captures of one company,
    // parsed by the production readers. Nothing about a ledger's relationship
    // to `Bank Accounts` or `Cash-in-Hand` is authored by this test, so a
    // captured bank row that did not look the way the gate assumes would fail
    // it rather than be assumed away.
    let ledgers = captured_demo_ledger_parents();
    assert_eq!(ledgers.len(), 88, "the whole captured catalogue is swept");
    let masters = observed(&ledgers, captured_demo_groups());
    for (ledger, reserved_group) in [
        ("HDFC Bank Current Account", "Bank Accounts"),
        ("ICICI Bank CA 4471", "Bank Accounts"),
        ("Cash", "Cash-in-Hand"),
        ("Petty Cash", "Cash-in-Hand"),
        ("Petty Cash Counter", "Cash-in-Hand"),
    ] {
        assert_eq!(
            masters.classify(ledger),
            CashBankState::Established { reserved_group },
            "captured ledger {ledger}"
        );
    }
    let established = ledgers
        .iter()
        .filter(|(name, _)| LegRequirement::Money.admits(&masters.classify(name)))
        .count();
    assert_eq!(
        established, 5,
        "no other captured ledger of the 88 is admitted as money"
    );
}

#[test]
fn captured_masters_establish_cash_and_refuse_every_other_captured_ledger() {
    let ledgers = captured_ledger_parents();
    let masters = observed(&ledgers, captured_groups());
    // `Cash` sits directly under the reserved Cash-in-Hand group.
    assert_eq!(
        masters.classify("Cash"),
        CashBankState::Established {
            reserved_group: "Cash-in-Hand"
        }
    );
    // A user-created group carries an empty RESERVEDNAME, so the walk climbs
    // through it to the predefined ancestor that actually classifies.
    assert_eq!(
        masters.classify("Bridge Nested Debtor WR4"),
        CashBankState::OtherReservedGroup {
            reserved_group: "Sundry Debtors".into()
        }
    );
    assert_eq!(
        masters.classify("WR2 Sales"),
        CashBankState::OtherReservedGroup {
            reserved_group: "Sales Accounts".into()
        }
    );
    // `Profit & Loss A/c` is the one captured ledger parented on the reserved
    // account root. The catalogue reader marks the captured `&#4; Primary`
    // (`TALLY_PROTOCOL_REFERENCE.md` §1.1(d)) instead of reading a control
    // character it then discarded, so the classifier sees the root itself —
    // still a refusal, and the reason now names the parent Tally returned.
    let root = masters.classify("Profit & Loss A/c");
    assert_eq!(root.state(), "not_established");
    assert!(
        root.detail().contains("account root"),
        "a root-parented ledger is reported as one: {}",
        root.detail()
    );
    for (name, _) in &ledgers {
        assert_eq!(
            LegRequirement::Money.admits(&masters.classify(name)),
            name == "Cash",
            "{name} classified against the captured group tree"
        );
    }
}

#[test]
fn exactly_the_captured_cash_and_bank_reserved_groups_are_admitted() {
    // Sweep every predefined group the live capture contains, to pin the
    // admitted set to observation rather than to recollection. The ledger side
    // of each edge is synthetic here, which is the point: the test above
    // establishes `Bank Accounts` and `Cash-in-Hand` from captured ledgers,
    // `a_captured_ledger_under_bank_od_is_established_as_bank` establishes
    // `Bank OD A/c` the same way, and this one establishes that no *other*
    // predefined group joins them.
    let groups = captured_groups();
    let admitted = groups
        .iter()
        .filter(|group| {
            LegRequirement::Money
                .admits(&observed(&under(&group.name), groups.clone()).classify("Probe Ledger"))
        })
        .map(|group| group.name.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        admitted,
        ["Bank Accounts", "Bank OD A/c", "Cash-in-Hand"],
        "captured group set admits only these as cash or bank"
    );
    // `Bank OCC A/c` is a documented Tally group that neither capture contains,
    // so a ledger under it is refused rather than matched on an unobserved
    // name. Bridge still knows it holds money — see
    // `a_money_group_bridge_will_not_admit_is_still_money_on_the_counterparty_side`.
    assert!(!groups.iter().any(|group| group.name == "Bank OCC A/c"));
    assert_eq!(
        observed(&under("Bank OCC A/c"), groups)
            .classify("Probe Ledger")
            .state(),
        "not_established"
    );
}

#[test]
fn a_user_created_group_at_the_account_root_ends_the_walk_as_the_root() {
    // A user may create a group directly under the account root, and a ledger
    // under it then walks to a parent that is no group row at all. The root
    // reaches this module through the tolerant reader, which repairs the
    // illegal `&#4;` character reference into a replacement marker — so it is
    // NOT a raw control character, and a classifier testing for one would
    // report "absent from the group collection" and hide the real shape.
    // The captured Group collection is what pins the spelling.
    let captured_root = captured_groups()
        .into_iter()
        .find(|group| group.name == "Capital Account")
        .and_then(|group| group.parent.nonempty_returned_text().map(str::to_string))
        .expect("a captured top-level group names the reserved root");
    assert!(captured_root.contains("Primary") && captured_root != "Primary");
    // The raw `U+0004` form is deliberately not recognised — the observed
    // PARENT carries the character reference, and the crate's root test is
    // defined against that. It still refuses, as an absent group.
    let raw = observed(&under("\u{4} Primary"), captured_demo_groups()).classify("Probe Ledger");
    assert_eq!(raw.state(), "not_established");
    for (spelling, is_root) in [(captured_root.as_str(), true), ("Primary", false)] {
        let mut rows = captured_groups();
        rows.push(TallyNamedMaster {
            name: "House Accounts".into(),
            parent: PartyLedgerMasterFieldObservation::Returned(spelling.to_string()),
            reserved_name: Some(String::new()),
        });
        let state = observed(&under("House Accounts"), rows).classify("Probe Ledger");
        assert_eq!(state.state(), "not_established");
        // A bare `Primary` is a group a user named that; none is captured,
        // so the walk reports it absent rather than calling it the root.
        assert_eq!(
            state.detail().contains("account root"),
            is_root,
            "{spelling:?}: {}",
            state.detail()
        );
    }
}

#[test]
fn a_padded_parent_does_not_resolve_to_a_group_it_does_not_name() {
    // The exactness of the hop is only as good as what reaches it. The
    // catalogue validator used to trim a ledger's PARENT, which absorbed the
    // difference upstream of the walk and let a padded reference resolve to a
    // group it does not byte-match — the pair the walk exists to refuse.
    let mut ledgers = captured_demo_ledger_parents();
    ledgers.push(("Padded Bank".into(), Some(" Bank Accounts ".into())));
    let masters = observed(&ledgers, captured_demo_groups());
    assert_eq!(masters.classify("Padded Bank").state(), "not_established");
    let refusals = cash_bank_refusals(
        &demo_batch("Payment", "Gujarat Poly Industries", "Padded Bank"),
        &masters,
        200_000,
    );
    assert!(refusals.is_refused(), "a padded reference funds nothing");
}

#[test]
fn a_renamed_predefined_group_still_classifies_by_its_reserved_identity() {
    // Section 8.2b measured a predefined group being renamed over XML while
    // RESERVEDNAME kept its original identity. Classification must survive it.
    let mut groups = captured_groups();
    let bank = groups
        .iter_mut()
        .find(|group| group.name == "Bank Accounts")
        .expect("captured bank group");
    bank.name = "Current Account".into();
    assert_eq!(bank.reserved_name.as_deref(), Some("Bank Accounts"));
    assert_eq!(
        observed(&under("Current Account"), groups.clone()).classify("Probe Ledger"),
        CashBankState::Established {
            reserved_group: "Bank Accounts"
        }
    );
    // The old name is now nobody's group, and resolves to nothing.
    assert_eq!(
        observed(&under("Bank Accounts"), groups)
            .classify("Probe Ledger")
            .state(),
        "not_established"
    );
}

#[test]
fn an_absent_ambiguous_or_unattributed_ancestor_is_refused() {
    let groups = captured_groups();
    for (ledgers, rows) in [
        // A parent group missing from the observed collection.
        (under("Imported Bank Group"), groups.clone()),
        // Tally returned no parent at all for the ledger.
        (vec![("Probe Ledger".to_string(), None)], groups.clone()),
        // Two rows share one name, so the hop has no single answer.
        (under("Bank Accounts"), {
            let mut rows = groups.clone();
            rows.push(TallyNamedMaster {
                name: "Bank Accounts".into(),
                parent: PartyLedgerMasterFieldObservation::Returned("Current Assets".into()),
                reserved_name: Some("Bank Accounts".into()),
            });
            rows
        }),
        // A reader that never captured RESERVEDNAME carries no identity claim,
        // which is not the same as an empty user-created marker.
        (under("Bank Accounts"), {
            let mut rows = groups.clone();
            for row in &mut rows {
                row.reserved_name = None;
            }
            rows
        }),
        // A cycle in the observed ancestry terminates instead of spinning.
        (under("Looping Group"), {
            let mut rows = groups.clone();
            rows.push(TallyNamedMaster {
                name: "Looping Group".into(),
                parent: PartyLedgerMasterFieldObservation::Returned("Looping Group".into()),
                reserved_name: Some(String::new()),
            });
            rows
        }),
    ] {
        let state = observed(&ledgers, rows).classify("Probe Ledger");
        assert_eq!(state.state(), "not_established");
        assert!(!state.detail().is_empty());
    }
    // A ledger absent from the catalogue cannot be classified from it either.
    assert_eq!(
        observed(&[], captured_groups())
            .classify("Probe Ledger")
            .state(),
        "not_established"
    );
}

fn rendered(voucher_type: &str, dr: &str, cr: &str) -> String {
    let voucher: ImportVoucher<String> = serde_json::from_value(json!({
        "bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":voucher_type,
        "narration":"Transfer to A & B","entries":[
            {"ledger":dr,"amount":"1000.00","side":"Dr"},
            {"ledger":cr,"amount":"1000.00","side":"Cr"}]
    }))
    .expect("voucher");
    let date = normalized_date(&voucher.date).unwrap();
    let entries = voucher.parsed_entries().expect("an import amount");
    render_import_xml(
        &crate::synthetic_company_name("Synthetic Book"),
        &[voucher.admitted(date, entries)],
        "batch-render",
    )
}

#[test]
fn a_bank_voucher_renders_the_verified_element_shape() {
    // Section 9.13: DATE and EFFECTIVEDATE both present and equal, the party
    // named on the side opposite the money, no VOUCHERNUMBER, and a debit as
    // ISDEEMEDPOSITIVE Yes with a negative amount.
    for (voucher_type, dr, cr, party) in [
        (
            "Payment",
            "Supplier A & B",
            "Bank",
            Some("Supplier A &amp; B"),
        ),
        (
            "Receipt",
            "Bank",
            "Customer A & B",
            Some("Customer A &amp; B"),
        ),
        ("Contra", "Cash", "Bank", None),
    ] {
        let xml = rendered(voucher_type, dr, cr);
        assert!(xml.contains(&format!("VCHTYPE=\"{voucher_type}\"")));
        assert!(xml.contains("<DATE>20260901</DATE><EFFECTIVEDATE>20260901</EFFECTIVEDATE>"));
        assert!(!xml.contains("<VOUCHERNUMBER>"));
        assert!(xml.contains("<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-1000.00</AMOUNT>"));
        assert!(xml.contains("<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>1000.00</AMOUNT>"));
        match party {
            Some(party) => assert!(
                xml.contains(&format!("<PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>")),
                "{voucher_type} names its party"
            ),
            // A Contra moves money between the company's own accounts.
            None => assert!(!xml.contains("<PARTYLEDGERNAME>")),
        }
        // Section 9.1b: one unescaped ampersand rejects the whole file.
        assert!(!xml.contains("A & B"));
    }
}

#[test]
fn a_bank_voucher_renders_its_debit_first_whatever_order_the_caller_used() {
    // Every measured file put the debit first. A caller's ordering is not a
    // fact about the batch, so it is canonicalised rather than refused — which
    // costs nothing and removes the variance instead of pushing it back.
    let credit_first: ImportVoucher<String> = serde_json::from_value(json!({
        "bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Payment",
        "entries":[{"ledger":"Bank","amount":"1000.00","side":"Cr"},
                   {"ledger":"Supplier","amount":"1000.00","side":"Dr"}]
    }))
    .expect("voucher");
    let date = normalized_date(&credit_first.date).unwrap();
    let entries = credit_first.parsed_entries().expect("an import amount");
    let credit_first = credit_first.admitted(date, entries);
    let xml = render_import_xml(
        &crate::synthetic_company_name("Synthetic Book"),
        std::slice::from_ref(&credit_first),
        "batch-render",
    );
    let debit = xml
        .find("<LEDGERNAME>Supplier</LEDGERNAME>")
        .expect("debit leg");
    let credit = xml
        .find("<LEDGERNAME>Bank</LEDGERNAME>")
        .expect("credit leg");
    assert!(debit < credit, "the debit is rendered first");
    // Reordering is a bank-shape rule; a Journal keeps the caller's order,
    // because its own measured file is what its byte-identity claim rests on.
    let mut journal = credit_first.clone();
    journal.voucher_type = VoucherType::Journal;
    let xml = render_import_xml(
        &crate::synthetic_company_name("Synthetic Book"),
        std::slice::from_ref(&journal),
        "batch-render",
    );
    assert!(
        xml.find("<LEDGERNAME>Bank</LEDGERNAME>") < xml.find("<LEDGERNAME>Supplier</LEDGERNAME>")
    );
}

#[test]
fn a_batch_mixing_the_two_rendered_shapes_is_refused() {
    // Payment and Receipt shared a file in the measured import — 61 and 54 in
    // one, 20 and 8 in another — so a heterogeneous bank file is qualified.
    // The reallocation Journals went in on their own, and no file has mixed a
    // Journal's shape with a bank one. Holding both citations at once is not
    // evidence for their union.
    let mut mixed = payload();
    mixed.vouchers[0].voucher_type = VoucherType::Journal;
    mixed.vouchers[1].voucher_type = VoucherType::Payment;
    assert_eq!(
        payload_verdict(&mixed),
        Err("voucher_type_shapes_mixed".to_string())
    );
    // Within a family, mixing stays allowed in both directions.
    for (first, second) in [
        (VoucherType::Payment, VoucherType::Receipt),
        (VoucherType::Contra, VoucherType::Payment),
        (VoucherType::Journal, VoucherType::Journal),
    ] {
        let mut same = payload();
        same.vouchers[0].voucher_type = first;
        same.vouchers[1].voucher_type = second;
        assert_eq!(refuse_mixed_shapes(&same.vouchers), Ok(()));
    }
}

#[test]
fn a_journal_file_keeps_the_shape_its_own_measurement_ran_on() {
    let xml = rendered("Journal", "Expense", "Bank");
    assert!(xml.contains("<DATE>20260901</DATE><VOUCHERTYPENAME>Journal</VOUCHERTYPENAME>"));
    assert!(!xml.contains("<EFFECTIVEDATE>"));
    assert!(!xml.contains("<PARTYLEDGERNAME>"));
}

/// One paired group read, shaped exactly like the catalogue read beside it and
/// answered with the captured live group collection.
fn group_read_plans() -> Vec<ScenarioPlan> {
    let captured = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-party-groups.utf16le.xml"
    );
    let groups = captured_group_collection();
    let mut plans = import_family_cycle_plans()[4..10].to_vec();
    for index in [1, 3] {
        plans[index].fixture = Fixture::SyntheticXml(groups.clone());
        plans[index].encoding = WireEncoding::Utf16LeNoBom;
        assert!(
            tally_protocol_simulator::encode(&plans[index].fixture.body(), plans[index].encoding)
                == captured,
            "the group response must preserve the captured bytes"
        );
    }
    plans
}

/// The build request sequence for a payload that carries a cash/bank voucher:
/// the Journal cycle plus a paired group read after each catalogue read.
pub(super) fn bank_build_plans() -> Vec<ScenarioPlan> {
    bank_build_plans_numbering(build_numbering_plans(&[]))
}

/// How many requests a bank build sends up to and including its numbering
/// read.
pub(super) const THROUGH_BANK_NUMBERING: usize = 2 + 10 + 6 + 6 + BUILD_NUMBERING_PLANS;

/// [`bank_build_plans`], its numbering read answered by `numbering`.
fn bank_build_plans_numbering(numbering: Vec<ScenarioPlan>) -> Vec<ScenarioPlan> {
    let cycle = import_family_cycle_plans();
    let probe = mode_tests::licensed_import_probe();
    [
        probe.clone(),
        cycle[..10].to_vec(),
        group_read_plans(),
        cycle[10..16].to_vec(),
        numbering,
        cycle[4..10].to_vec(),
        group_read_plans(),
        build_preflight_plans(),
        probe,
    ]
    .concat()
}

pub(super) fn captured_bank_payload() -> ImportPayload {
    let wire: ImportPayload<String> = serde_json::from_value(json!({"company_guid":CAPTURED_GUID,"vouchers":[
        {"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Payment","narration":"Settled on account",
         "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"12.50","side":"Dr"},
                    {"ledger":"Cash","amount":"12.50","side":"Cr"}]},
        {"bridge_txn_id":"txn-002","date":"2026-09-02","voucher_type":"Receipt",
         "entries":[{"ledger":"Cash","amount":"7.50","side":"Dr"},
                    {"ledger":"WR2 Sales","amount":"7.50","side":"Cr"}]}
    ]}))
    .expect("captured bank payload");
    saved(&wire)
}

pub(super) fn bank_server(directory: &std::path::Path, port: u16) -> Server {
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
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

/// The committed series answers of 13 October 2026 through the build tool: a
/// Receipt without a number, built against the answer taken with the Receipt
/// type set to "Renumber Vouchers", is refused under the sub-method's code and
/// names Receipt; against the answer taken before the change it is built.
/// The join is edited (see `captured_numbering_answers`): the four rows carry
/// the masters capture's GUIDs and AlterIDs of 1 to 4. Their method,
/// sub-method and duplicate setting are as captured.
#[tokio::test]
async fn the_captured_series_answers_decide_a_numberless_receipt_through_the_build() {
    use super::super::numbering_fixtures::captured_numbering_answers;
    let numbering = |series: &[u8]| {
        build_numbering_plans_answering(
            captured_numbering_answers(CAPTURED_GUID, series),
            &mode_tests::licensed_import_probe(),
        )
    };
    let receipt = || {
        let mut payload = captured_bank_payload();
        payload.vouchers.remove(0);
        assert_eq!(payload.vouchers[0].voucher_type.as_str(), "Receipt");
        assert_eq!(payload.vouchers[0].voucher_number, None);
        serde_json::to_value(payload).unwrap()
    };

    let mut plans = bank_build_plans_numbering(numbering(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/voucher_type_numbering_m8r_x4_series.utf16le.xml"
    )));
    plans.truncate(THROUGH_BANK_NUMBERING);
    let simulator = SequenceSimulator::spawn(plans).expect("bank build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let refused = server.build_import_xml(&receipt()).await.unwrap();
    let result = &refused.payload["result"];
    assert_eq!(result["state"], "refused", "{result}");
    assert_eq!(result["reason"], "import_voucher_numbering_not_retain");
    assert_eq!(
        result["refused_types"],
        json!([{"voucher_type":"Receipt","observed":{"observation":"observed","method":"automatic","sub_method":"auto_renumber","duplicates":"not_prevented"}}])
    );
    assert_eq!(simulator.finish().unwrap().len(), THROUGH_BANK_NUMBERING);
    assert_eq!(written_files(directory.path()), 0);

    let plans = bank_build_plans_numbering(numbering(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/voucher_type_numbering_m8r_x0_series.utf16le.xml"
    )));
    let whole = plans.len();
    let simulator = SequenceSimulator::spawn(plans).expect("bank build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let built = server.build_import_xml(&receipt()).await.unwrap();
    assert_eq!(
        built.payload["result"]["voucher_count"], 1,
        "{}",
        built.payload
    );
    assert_eq!(simulator.finish().unwrap().len(), whole);
    assert_eq!(written_files(directory.path()), 1);
}

#[tokio::test]
async fn a_payment_and_receipt_batch_builds_against_the_captured_masters() {
    let simulator = SequenceSimulator::spawn(bank_build_plans()).expect("bank build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let built = server
        .build_import_xml(&serde_json::to_value(captured_bank_payload()).unwrap())
        .await
        .unwrap();
    let result = &built.payload["result"];
    assert_eq!(result["voucher_count"], 2);
    let batch_id = result["batch_id"].as_str().expect("batch id");
    let xml = std::fs::read_to_string(
        directory
            .path()
            .join("imports")
            .join(format!("{batch_id}.xml")),
    )
    .expect("written import file");
    assert!(xml.contains("VCHTYPE=\"Payment\""));
    assert!(xml.contains("VCHTYPE=\"Receipt\""));
    assert!(xml.contains("<PARTYLEDGERNAME>Bridge Nested Debtor WR4</PARTYLEDGERNAME>"));
    assert!(xml.contains("<PARTYLEDGERNAME>WR2 Sales</PARTYLEDGERNAME>"));
    assert!(xml.contains("<EFFECTIVEDATE>20260901</EFFECTIVEDATE>"));
    assert!(!xml.contains("<VOUCHERNUMBER>"));
    // The stale-classification warning is bank-gated and belongs here, beside
    // the always-present company-identity warning — this batch is exactly the
    // Payment/Receipt shape §9.13 and agent_import_cash_bank.rs's module
    // header both describe as vulnerable to a regroup after this build.
    let warnings = result["warnings"]
        .as_array()
        .expect("warnings array")
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("Regrouping a ledger afterwards")),
        "stale-classification warning missing from a bank batch: {warnings:?}"
    );
    // §9.13's measured slice is one licensed instance; this batch's own
    // observed profile rides beside it rather than being asserted as a match.
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("measured on licensed TallyPrime 7.1 Gold only")),
        "release-evidence warning missing from a bank batch: {warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("Confirm the loaded company before importing")),
        "company-identity warning missing from a bank batch: {warnings:?}"
    );
    assert!(
        !warnings
            .iter()
            .any(|warning| warning.contains("more than two entries")),
        "a two-entry bank batch must not carry the multi-entry warning: {warnings:?}"
    );
    assert_eq!(
        result["live_evidence"],
        json!([{"observation":"licensed_bank_voucher_import",
            "report":"docs/tally/TALLY_PROTOCOL_REFERENCE.md",
            "voucher_types":["Payment","Receipt"]}])
    );
    // Posting is off here and the batch is one the setting would admit, so the
    // user is told of the setting first and the file route follows.
    assert!(result["next_step"]
        .as_str()
        .unwrap()
        .starts_with("Tell the user that this connection cannot post."));
    assert!(result["next_step"]
        .as_str()
        .unwrap()
        .contains("Until then: confirm the loaded company matches this batch"));
    // Its first verification is what a later amendment compares against
    // (#239), so the manual import step asks for it at once.
    assert!(result["next_step"]
        .as_str()
        .unwrap()
        .contains("call verify_import right away"));
    // A cash/bank payload reads the group collection twice, exactly as it reads
    // the catalogue twice, and the whole sequence is consumed.
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );
}

/// bridge#466 through the tool call, not the builder: a three-entry Receipt
/// passes argument validation, admission and both group reads, writes a file,
/// and says in its own result that the shape rests on narrower evidence,
/// labelled as §9.3's hand-built gateway readback — it must not borrow §9.13's
/// two-entry evidence.
#[tokio::test]
async fn a_multi_entry_receipt_builds_through_tools_call_and_says_it_is_unqualified() {
    let payload: ImportPayload<String> = serde_json::from_value(json!({"company_guid":CAPTURED_GUID,"vouchers":[
        {"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Receipt","narration":"Shared deposit",
         "entries":[{"ledger":"Cash","amount":"20.00","side":"Dr"},
                    {"ledger":"Bridge Nested Debtor WR4","amount":"12.50","side":"Cr"},
                    {"ledger":"WR2 Sales","amount":"7.50","side":"Cr"}]}
    ]}))
    .expect("multi-entry payload");
    let simulator = SequenceSimulator::spawn(bank_build_plans()).expect("bank build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let response = server
        .call_tool_response("build_import_xml", serde_json::to_value(&payload).unwrap())
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 1, "{response}");
    // The build records each ledger with the GUID its catalogue read bound it
    // to (#239), exactly as the captured catalogue gives them.
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    let bound = |name: &str, suffix: &str| BoundLedger {
        name: name.into(),
        guid: format!("61c6de69-1748-461c-ad3f-162cb949df9f-{suffix}"),
    };
    assert_eq!(
        saved.binding.ledgers().map(<[_]>::to_vec),
        Some(vec![
            bound("Bridge Nested Debtor WR4", "000000d5"),
            bound("Cash", "0000001f"),
            bound("WR2 Sales", "000000d0"),
        ])
    );
    // No answer named a cash-in-hand ledger, and the build says so (#815).
    assert_eq!(saved.cash_in_hand_ledgers, Some(Vec::new()));
    assert_eq!(
        result["live_evidence"],
        json!([{"observation":"hand_built_gateway_readback",
            "report":"docs/tally/TALLY_PROTOCOL_REFERENCE_WRITE_RESPONSES_AND_MASTERS.md",
            "voucher_types":["Receipt"]}])
    );
    let warnings = result["warnings"].as_array().expect("warnings array");
    assert!(
        warnings.iter().any(|warning| warning
            .as_str()
            .unwrap()
            .contains("no multi-entry Payment or Contra has been, and none of the three, including that Receipt, through Tally's Import menu")),
        "multi-entry warning missing: {warnings:?}"
    );
    let xml = std::fs::read_to_string(
        directory
            .path()
            .join("imports")
            .join(format!("{}.xml", result["batch_id"].as_str().unwrap())),
    )
    .expect("written import file");
    assert_eq!(xml.matches("<ALLLEDGERENTRIES.LIST>").count(), 3, "{xml}");
    assert!(xml.contains("<PARTYLEDGERNAME>Bridge Nested Debtor WR4</PARTYLEDGERNAME>"));
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );
}

fn demo_batch(voucher_type: &str, dr: &str, cr: &str) -> ImportPayload {
    let wire: ImportPayload<String> =
        serde_json::from_value(json!({"company_guid":AARAV_GUID,"vouchers":[
            {"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":voucher_type,
             "entries":[{"ledger":dr,"amount":"1000.00","side":"Dr"},
                        {"ledger":cr,"amount":"1000.00","side":"Cr"}]}
        ]}))
        .expect("demo batch");
    saved(&wire)
}

#[test]
fn a_payment_between_two_money_ledgers_is_refused_as_a_contra() {
    // `Dr Cash, Cr HDFC Bank Current Account` balances, names two distinct
    // captured ledgers, and puts money on the side Tally requires — every
    // structural rule passes. It is still a Contra, and admitting it as a
    // Payment files it in the Payment register: exactly the misfiling this
    // gate exists to stop. Only classifying the counterparty leg catches it.
    let masters = observed(&captured_demo_ledger_parents(), captured_demo_groups());
    let party = "Gujarat Poly Industries";
    for (voucher_type, dr, cr, counterparty_side) in [
        ("Payment", "Cash", "HDFC Bank Current Account", "Dr"),
        ("Receipt", "HDFC Bank Current Account", "Cash", "Cr"),
    ] {
        let refusals = cash_bank_refusals(&demo_batch(voucher_type, dr, cr), &masters, 200_000);
        let refused = refusals
            .ledgers
            .iter()
            .find(|leg| leg["requires"] == "not_cash_bank")
            .expect("the counterparty leg is classified too");
        assert_eq!(refused["side"], json!(counterparty_side));
        assert!(refused["refused_because"]
            .as_str()
            .expect("a refused leg says why")
            .contains("Contra"));
    }
    // The same two ledgers as a Contra are exactly right, and each type is
    // admitted when its counterparty really is one.
    for (voucher_type, dr, cr) in [
        ("Contra", "Cash", "HDFC Bank Current Account"),
        ("Payment", party, "HDFC Bank Current Account"),
        ("Receipt", "HDFC Bank Current Account", party),
    ] {
        let refusals = cash_bank_refusals(&demo_batch(voucher_type, dr, cr), &masters, 200_000);
        assert!(refusals.ledgers.is_empty(), "{voucher_type} {dr} / {cr}");
    }
}

/// The licensed-lab `List of Groups` and `StandardLedgerCatalogV1` reads of
/// `BRIDGE SHAPE LAB`, sent with the requests the build renders. Its `HDFC CC`
/// is the one captured ledger in this tree whose parent is `Bank OD A/c`.
const SHAPE_LAB_GUID: &str = "3a6bd6e1-b835-4bff-89dd-8a6af138c346";

fn utf16le(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .expect("captured BOM-less UTF-16LE")
}

fn captured_shape_lab_masters() -> (Vec<(String, Option<String>)>, Vec<TallyNamedMaster>) {
    let catalogue = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-shape-lab-ledger-catalogue-v2.utf16le.xml"
    ));
    let ledgers = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "BRIDGE SHAPE LAB",
        SHAPE_LAB_GUID,
    )
    .expect("captured Shape Lab catalogue rows")
    .parents()
    .map(|(name, parent)| (name.to_string(), parent.map(str::to_string)))
    .collect();
    let groups = bridge_tally_protocol::native_outstandings::parse_native_group_snapshot(
        &utf16le(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/native-shape-lab-groups.utf16le.xml"
        )),
        SHAPE_LAB_GUID,
    )
    .expect("captured Shape Lab group rows");
    (ledgers, groups)
}

#[test]
fn a_captured_ledger_under_bank_od_is_established_as_bank() {
    // Both sides of the edge are verbatim captures parsed by the production
    // readers: the catalogue row naming `Bank OD A/c` as `HDFC CC`'s parent,
    // and the group row carrying that reserved identity. That is the evidence
    // an overdraft or cash-credit account needed before it could fund a
    // Payment or sit in a Contra.
    let (ledgers, groups) = captured_shape_lab_masters();
    assert_eq!(ledgers.len(), 44, "the whole captured catalogue is swept");
    assert!(ledgers
        .iter()
        .any(|(name, parent)| name == "HDFC CC" && parent.as_deref() == Some("Bank OD A/c")));
    assert!(groups.iter().any(|group| group.name == "Bank OD A/c"
        && group.reserved_name.as_deref() == Some("Bank OD A/c")));
    let masters = observed(&ledgers, groups);
    assert_eq!(
        masters.classify("HDFC CC"),
        CashBankState::Established {
            reserved_group: "Bank OD A/c"
        }
    );
    let money = ledgers
        .iter()
        .filter(|(name, _)| LegRequirement::Money.admits(&masters.classify(name)))
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        money,
        [
            "Bank of Baroda CA",
            "Cash",
            "HDFC CC",
            // A probe ledger a lab reparent test left under a bank group.
            "Shape Reparent Probe 20260922"
        ],
        "no other captured ledger of the 44 is admitted as money"
    );
    for (voucher_type, dr, cr) in [
        ("Contra", "HDFC CC", "Bank of Baroda CA"),
        ("Payment", "Power Charges", "HDFC CC"),
        ("Receipt", "HDFC CC", "Shape Buyer 1"),
    ] {
        let refusals = cash_bank_refusals(&demo_batch(voucher_type, dr, cr), &masters, 200_000);
        assert!(refusals.ledgers.is_empty(), "{voucher_type} {dr} / {cr}");
    }
    // Still money on the counterparty side: a Payment from one bank into the
    // overdraft is a Contra, and is refused as one.
    let refusals = cash_bank_refusals(
        &demo_batch("Payment", "HDFC CC", "Bank of Baroda CA"),
        &masters,
        200_000,
    );
    assert!(!refusals.ledgers.is_empty());
}

#[test]
fn a_money_group_bridge_will_not_admit_is_still_money_on_the_counterparty_side() {
    // `Bank OCC A/c` is documented by Tally and appears in neither captured
    // group set, so a ledger under it is refused on a leg that must hold
    // money. Asking only whether the counterparty was *admitted* would then
    // read that same refusal as "not money" and wave through exactly the
    // bank-to-bank Payment the counterparty leg exists to catch.
    //
    // The group row here is synthetic — that is the whole scenario, a book
    // carrying a group no capture in this tree contains.
    let mut groups = captured_demo_groups();
    groups.push(TallyNamedMaster {
        name: "Bank OCC A/c".into(),
        parent: PartyLedgerMasterFieldObservation::Returned("Loans (Liability)".into()),
        reserved_name: Some("Bank OCC A/c".into()),
    });
    let mut ledgers = captured_demo_ledger_parents();
    ledgers.push(("Cash Credit Account".into(), Some("Bank OCC A/c".into())));
    let masters = observed(&ledgers, groups);
    assert_eq!(
        masters.classify("Cash Credit Account"),
        CashBankState::UnadmittedMoney {
            reserved_group: "Bank OCC A/c",
            gap: "that identity has never appeared in a captured group set",
        }
    );
    // Refused on the money leg: the identity has never been observed.
    let refusals = cash_bank_refusals(
        &demo_batch("Payment", "Gujarat Poly Industries", "Cash Credit Account"),
        &masters,
        200_000,
    );
    assert!(
        !refusals.ledgers.is_empty(),
        "an unobserved money group funds nothing"
    );
    // And refused on the counterparty leg: it is money, so this is a Contra.
    let refusals = cash_bank_refusals(
        &demo_batch(
            "Payment",
            "Cash Credit Account",
            "HDFC Bank Current Account",
        ),
        &masters,
        200_000,
    );
    assert!(
        !refusals.ledgers.is_empty(),
        "money on both sides is a Contra"
    );
    let counterparty = refusals
        .ledgers
        .iter()
        .find(|leg| leg["requires"] == "not_cash_bank")
        .expect("the counterparty leg is classified");
    assert_eq!(counterparty["state"], "cash_bank_unadmitted");
    assert!(counterparty["refused_because"]
        .as_str()
        .expect("a refused leg says why")
        .contains("Contra"));
    // A Contra between the two is refused as well, because the money leg's
    // rule still applies. Both refusals are the same ignorance, and neither
    // side quietly assumes the other's answer.
    let refusals = cash_bank_refusals(
        &demo_batch("Contra", "Cash Credit Account", "HDFC Bank Current Account"),
        &masters,
        200_000,
    );
    assert!(!refusals.ledgers.is_empty());
}

#[test]
fn one_misfiled_ledger_reports_once_however_many_vouchers_repeat_it() {
    // A refusal has to stay small enough to survive the response cap, or the
    // caller gets a generic size error instead of the thing to fix. Reporting
    // per leg had no bound — a 1,000-voucher batch produced up to 2,000 rows.
    // Per distinct ledger, the payload's own MAX_MASTER_NAMES limit caps it.
    let masters = observed(&captured_demo_ledger_parents(), captured_demo_groups());
    let mut batch = demo_batch("Payment", "Cash", "HDFC Bank Current Account");
    let template = batch.vouchers[0].clone();
    for index in 1..200 {
        let mut voucher = template.clone();
        voucher.bridge_txn_id = format!("txn-{index:03}");
        batch.vouchers.push(voucher);
    }
    let refusals = cash_bank_refusals(&batch, &masters, 200_000);
    assert_eq!(refusals.legs, 200, "every failing leg is still counted");
    assert_eq!(
        refusals.ledgers.len(),
        1,
        "200 copies of one problem is one problem"
    );
    // The count is what tells a caller this poisons the batch rather than one
    // voucher, and the first label is where to look.
    assert_eq!(refusals.ledgers[0]["first_bridge_txn_id"], "txn-001");
    // Deduplication is per (ledger, requirement), not per ledger: one ledger
    // can fail as funding in one voucher and as counterparty in another, and
    // those are two different things to fix. `Cash Credit Account` is money
    // Bridge will not admit, so it fails on both.
    let mut groups = captured_demo_groups();
    groups.push(TallyNamedMaster {
        name: "Bank OCC A/c".into(),
        parent: PartyLedgerMasterFieldObservation::Returned("Loans (Liability)".into()),
        reserved_name: Some("Bank OCC A/c".into()),
    });
    let mut ledgers = captured_demo_ledger_parents();
    ledgers.push(("Cash Credit Account".into(), Some("Bank OCC A/c".into())));
    let masters = observed(&ledgers, groups);
    let mut both_ways = demo_batch("Payment", "Gujarat Poly Industries", "Cash Credit Account");
    let mut counterparty = demo_batch(
        "Payment",
        "Cash Credit Account",
        "HDFC Bank Current Account",
    )
    .vouchers
    .remove(0);
    counterparty.bridge_txn_id = "txn-002".into();
    both_ways.vouchers.push(counterparty);
    let refusals = cash_bank_refusals(&both_ways, &masters, 200_000);
    assert_eq!(refusals.legs, 2);
    assert_eq!(refusals.ledgers.len(), 2, "one ledger, two things to fix");
    let named = serde_json::to_value(party_name("Cash Credit Account")).unwrap();
    assert!(refusals.ledgers.iter().all(|row| row["ledger"] == named));
    let mut requirements = refusals
        .ledgers
        .iter()
        .map(|row| row["requires"].as_str().unwrap())
        .collect::<Vec<_>>();
    requirements.sort();
    assert_eq!(requirements, ["cash_bank", "not_cash_bank"]);
}

#[test]
fn a_tiny_response_cap_cannot_admit_a_batch_whose_legs_failed() {
    // The refusal rows are presentation and are bounded by a display budget;
    // the verdict is the leg count. Reading the row vector as the verdict let
    // a batch with failing cash/bank legs write its file whenever the cap was
    // small enough to omit every row — an accounting check made switchable by
    // BRIDGE_AGENT_MAX_BYTES.
    let masters = observed(&captured_demo_ledger_parents(), captured_demo_groups());
    let batch = demo_batch("Payment", "Cash", "HDFC Bank Current Account");
    for cap in [200_000, 4_096, 256] {
        let refusals = cash_bank_refusals(&batch, &masters, cap);
        assert!(refusals.legs > 0, "the leg fails at every cap");
        assert!(refusals.is_refused(), "cap {cap} still refuses the batch");
    }
    // The cap that empties the rows is the case that regressed.
    let mut wide = batch.clone();
    let template = wide.vouchers[0].clone();
    let mut ledgers = captured_demo_ledger_parents();
    wide.vouchers.clear();
    for index in 0..8 {
        let ledger = format!("{index:02} {}", "N".repeat(MAX_MASTER_NAME_CHARS - 3));
        ledgers.push((ledger.clone(), Some("Cash-in-Hand".into())));
        let mut voucher = template.clone();
        voucher.bridge_txn_id = format!("txn-{index:02}");
        voucher.entries[0].ledger = ledger;
        wide.vouchers.push(voucher);
    }
    let refusals = cash_bank_refusals(&wide, &observed(&ledgers, captured_demo_groups()), 256);
    assert!(refusals.ledgers.is_empty(), "no row fits this cap");
    assert!(refusals.is_refused(), "and the batch is still refused");
}

#[test]
fn a_counterparty_that_cannot_be_classified_is_refused() {
    // Both legs need a positive fact; they differ only in which one. An
    // unresolved counterparty is not evidence that it holds no money, and the
    // failure it hides is the silent one — a misjudged money leg makes Tally
    // reject the import, while a misjudged counterparty files a Contra into the
    // Payment register and is found later, in the wrong place.
    //
    // The cost is small because an ordinary party never lands here: one under
    // `Sundry Debtors` resolves directly, and one under a user-created group
    // walks up to its reserved ancestor. Only anomalies reach this state.
    let mut ledgers = captured_demo_ledger_parents();
    ledgers.push(("Imported Party".into(), Some("Migrated Debtors".into())));
    let masters = observed(&ledgers, captured_demo_groups());
    assert_eq!(
        masters.classify("Imported Party").state(),
        "not_established"
    );
    let refusals = cash_bank_refusals(
        &demo_batch("Payment", "Imported Party", "HDFC Bank Current Account"),
        &masters,
        200_000,
    );
    assert_eq!(refusals.ledgers.len(), 1);
    assert_eq!(refusals.ledgers[0]["requires"], "not_cash_bank");
    // The refusal distinguishes the two ways a counterparty fails, because the
    // fixes differ: one is the wrong voucher type, the other an unresolvable
    // group. Saying "book it as a Contra" here would be wrong advice.
    let because = refusals.ledgers[0]["refused_because"].as_str().unwrap();
    assert!(because.contains("could not be classified"));
    assert!(!because.contains("Contra"));
    // A party the walk *does* resolve to a non-money identity still passes.
    let refusals = cash_bank_refusals(
        &demo_batch(
            "Payment",
            "Gujarat Poly Industries",
            "HDFC Bank Current Account",
        ),
        &masters,
        200_000,
    );
    assert!(refusals.ledgers.is_empty());
    assert_eq!(refusals.legs, 0);
}

#[test]
fn a_known_non_money_reserved_identity_is_still_admitted_as_a_counterparty() {
    // Regression: NON_MONEY_RESERVED_GROUPS must not narrow admission for the
    // identities it already knows about. `Sundry Debtors` is one of the 25
    // observed non-money identities, captured in both companies, and a party
    // resolving to it is exactly the ordinary case the counterparty leg exists
    // to pass.
    let masters = observed(&under("Sundry Debtors"), captured_demo_groups());
    assert_eq!(
        masters.classify("Probe Ledger"),
        CashBankState::OtherReservedGroup {
            reserved_group: "Sundry Debtors".into()
        }
    );
    assert!(LegRequirement::Counterparty.admits(&masters.classify("Probe Ledger")));
    // And the same holds through the full batch path: a real captured party
    // under Sundry Creditors funds nothing and is admitted as a counterparty.
    let masters = observed(&captured_demo_ledger_parents(), captured_demo_groups());
    let refusals = cash_bank_refusals(
        &demo_batch(
            "Payment",
            "Gujarat Poly Industries",
            "HDFC Bank Current Account",
        ),
        &masters,
        200_000,
    );
    assert!(
        refusals.ledgers.is_empty(),
        "a known non-money counterparty must still be admitted: {:?}",
        refusals.ledgers
    );
}

#[test]
fn an_unknown_reserved_identity_is_refused_as_a_counterparty_rather_than_admitted() {
    // An identity in neither table is unknown, not non-money — see
    // NON_MONEY_RESERVED_GROUPS's doc comment. Before this change the final
    // `None` arm of `classify` read any such identity as proof of "holds no
    // money", which would admit it here. The invented RESERVEDNAME below is
    // deliberately not one of the 28 either captured company exhibits.
    let mut groups = captured_demo_groups();
    groups.push(TallyNamedMaster {
        name: "Escrow Holdback A/c".into(),
        parent: PartyLedgerMasterFieldObservation::Returned("Current Liabilities".into()),
        reserved_name: Some("Escrow Holdback A/c".into()),
    });
    let mut ledgers = captured_demo_ledger_parents();
    ledgers.push(("Retention Party".into(), Some("Escrow Holdback A/c".into())));
    let masters = observed(&ledgers, groups);
    let state = masters.classify("Retention Party");
    assert_eq!(state.state(), "not_established");
    assert_eq!(
        state.detail(),
        "The group's reserved identity is one no captured response exhibits, so it establishes neither that the ledger holds money nor that it does not."
    );
    assert!(
        !LegRequirement::Counterparty.admits(&state),
        "an unknown reserved identity must not be admitted as a counterparty"
    );
    let refusals = cash_bank_refusals(
        &demo_batch("Payment", "Retention Party", "HDFC Bank Current Account"),
        &masters,
        200_000,
    );
    assert_eq!(
        refusals.legs, 1,
        "an unknown counterparty refuses the build"
    );
    assert_eq!(refusals.ledgers.len(), 1);
    let refused = &refusals.ledgers[0];
    assert_eq!(refused["requires"], "not_cash_bank");
    assert_eq!(refused["state"], "not_established");
    let because = refused["refused_because"].as_str().unwrap();
    // Distinguishes it from the money-side refusal in two ways: the wording
    // names a counterparty specifically, and it never suggests a Contra —
    // this ledger is not known money, only unclassified, and advising a
    // Contra about a ledger nobody has classified would be wrong.
    assert!(because.contains("no captured response exhibits"));
    assert!(because.contains("could not be classified either way"));
    assert!(!because.contains("Contra"));
    // The money-side refusal for the very same unresolved identity carries
    // only the bare detail sentence, with none of the counterparty wrapping —
    // that difference is what "distinguishes the refusal" means here.
    let money_refusal = LegRequirement::Money
        .refusal(&state, "Payment")
        .expect("money side also refuses an unresolved identity");
    assert!(!money_refusal.contains("could not be classified either way"));
    assert!(!money_refusal.contains("counterparty"));
    assert_eq!(money_refusal, state.detail());
}

#[test]
fn refusal_diagnostics_stay_inside_a_byte_budget() {
    // Deduplication bounds the row count, not their size: a batch may name
    // MAX_MASTER_NAMES ledgers of MAX_MASTER_NAME_CHARS each, which passes the
    // response cap on names alone. Whole rows are dropped and counted rather
    // than truncating a ledger name, because the exact live spelling is the
    // one thing a caller needs to fix the batch.
    let mut ledgers = captured_demo_ledger_parents();
    let mut batch = demo_batch(
        "Payment",
        "Gujarat Poly Industries",
        "HDFC Bank Current Account",
    );
    let template = batch.vouchers[0].clone();
    batch.vouchers.clear();
    for index in 0..MAX_MASTER_NAMES {
        let ledger = format!("{index:03} {}", "N".repeat(MAX_MASTER_NAME_CHARS - 4));
        ledgers.push((ledger.clone(), Some("Migrated Debtors".into())));
        let mut voucher = template.clone();
        voucher.bridge_txn_id = format!("txn-{index:03}");
        voucher.entries[0].ledger = ledger;
        batch.vouchers.push(voucher);
    }
    let masters = observed(&ledgers, captured_demo_groups());
    let refusals = cash_bank_refusals(&batch, &masters, 200_000);
    assert_eq!(refusals.legs, MAX_MASTER_NAMES);
    assert!(refusals.omitted > 0, "this batch does not fit");
    assert_eq!(
        refusals.ledgers.len() + refusals.omitted,
        MAX_MASTER_NAMES,
        "every distinct failure is either reported or counted"
    );
    assert!(!refusals.ledgers.is_empty(), "at least one is actionable");
    let bytes = serde_json::to_string(&json!(refusals.ledgers))
        .unwrap()
        .len();
    assert!(
        bytes <= refusal_diagnostic_budget(200_000) + MAX_MASTER_NAME_CHARS * 2,
        "diagnostics stayed within budget, got {bytes}"
    );
    // No row is exempted to guarantee "at least one". An exempt row reproduced
    // the very size failure the budget prevents, and a name trimmed to fit is
    // worse than an absent one because a ledger matches by exact codepoint.
    // The counts are integers and always survive, so a caller on a tiny cap
    // still learns how many refusals it cannot see.
    assert!(refusal_diagnostic_budget(256) < refusal_diagnostic_budget(200_000));
    let tight = cash_bank_refusals(&batch, &masters, 256);
    assert_eq!(tight.legs, MAX_MASTER_NAMES);
    assert_eq!(
        tight.ledgers.len() + tight.omitted,
        MAX_MASTER_NAMES,
        "every failure is reported or counted, at any cap"
    );
    for row in &tight.ledgers {
        assert!(
            serde_json::to_string(row).unwrap().len() <= refusal_diagnostic_budget(256),
            "no row is exempt from the budget"
        );
    }
    // One oversized row does not discard the shorter refusals behind it: the
    // short ledger's voucher comes last, so every long name is tried first and
    // would otherwise take it down with them.
    let mut mixed = batch.clone();
    let short = "AA Bank";
    ledgers.push((short.to_string(), Some("Migrated Debtors".into())));
    let mut voucher = template.clone();
    voucher.bridge_txn_id = "txn-short".into();
    voucher.entries[0].ledger = short.into();
    mixed.vouchers.push(voucher);
    let refusals = cash_bank_refusals(&mixed, &observed(&ledgers, captured_demo_groups()), 2_048);
    assert!(
        refusals
            .ledgers
            .iter()
            .any(|row| row["ledger"] == serde_json::to_value(party_name(short)).unwrap()),
        "the short row survives a budget the long ones exhaust"
    );
}

#[tokio::test]
async fn a_bank_voucher_carrying_a_reference_is_refused_before_any_read() {
    // Section 9.13's measured shape has no REFERENCE element, and nothing
    // downstream would notice if Tally dropped or rewrote one: verify_import
    // compares accounting entries, not this annotation.
    for voucher_type in [
        VoucherType::Payment,
        VoucherType::Receipt,
        VoucherType::Contra,
    ] {
        let directory = tempfile::tempdir().unwrap();
        let server = bank_server(directory.path(), 9);
        let mut input = captured_bank_payload();
        input.vouchers.truncate(1);
        input.vouchers[0].voucher_type = voucher_type;
        input.vouchers[0].reference = Some("NEFT-REF".into());
        let error = server
            .build_import_xml(&serde_json::to_value(input).unwrap())
            .await
            .err()
            .unwrap();
        assert_eq!(error.code, "voucher_reference_unqualified_for_type");
        assert!(error.evidence.is_none(), "refusal precedes any source read");
    }
    // A Journal still carries one; this is a per-type rule, not a new global.
    let mut journal = payload().vouchers.remove(0);
    journal.voucher_type = VoucherType::Journal;
    journal.reference = Some("JV-REF".into());
    assert_eq!(
        payload_verdict(&ImportPayload {
            company_guid: GUID.into(),
            vouchers: vec![journal],
            amends_batch_id: None,
        }),
        Ok(())
    );
}

#[tokio::test]
async fn a_contra_leg_outside_cash_and_bank_is_refused_without_writing_a_file() {
    let plans = bank_build_plans();
    // The refusal lands on the first group read, so the plan stops there.
    let simulator = SequenceSimulator::spawn(plans[..18].to_vec()).expect("bank refusal plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let mut input = captured_bank_payload();
    input.vouchers.truncate(1);
    input.vouchers[0].voucher_type = VoucherType::Contra;
    let refused = server
        .build_import_xml(&serde_json::to_value(input).unwrap())
        .await
        .unwrap();
    let result = &refused.payload["result"];
    assert_eq!(result["state"], "refused");
    assert_eq!(result["reason"], "cash_bank_ledger_not_established");
    // Only the failing leg is reported, and it is reported per ledger rather
    // than per voucher: the admitted `Cash` leg needs no action, and a ledger
    // in the wrong group fails identically in every voucher that names it.
    let refused = result["refused_ledgers"]
        .as_array()
        .expect("refused ledgers");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0]["side"], json!("Dr"));
    assert_eq!(refused[0]["state"], "not_cash_bank");
    assert_eq!(refused[0]["requires"], "cash_bank");
    assert_eq!(refused[0]["first_bridge_txn_id"], "txn-001");
    assert_eq!(result["refused_leg_count"], 1);
    assert!(result["group_evidence_sha256"].as_str().is_some_and(
        |digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    ));
    assert!(!directory.path().join("imports").exists());
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
    assert_eq!(simulator.finish().expect("requests").len(), 18);
}

#[tokio::test]
async fn a_journal_only_batch_reads_no_group_collection() {
    // The Journal path keeps the exact request sequence its own qualification
    // was measured on; nothing here widened it.
    let simulator = SequenceSimulator::spawn(
        qualified_import_cycle_plans()[..QUALIFIED_BUILD_REQUESTS].to_vec(),
    )
    .expect("simulator");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    server
        .build_import_xml(&serde_json::to_value(captured_catalogue_payload()).unwrap())
        .await
        .unwrap();
    assert_eq!(
        simulator.finish().expect("requests").len(),
        QUALIFIED_BUILD_REQUESTS
    );
}

#[tokio::test]
async fn a_bank_batch_verifies_through_the_rewrites_tally_makes_to_it() {
    // Two rewrites are already recorded against the import path: under
    // automatic numbering Tally assigns its own voucher number (section 9.8),
    // and it does not promise to return entries in the order they were sent
    // (section 12a.4). Readback must survive both — a batch that posts
    // correctly and then fails its own verification is worse than useless.
    for voucher_type in [
        VoucherType::Payment,
        VoucherType::Receipt,
        VoucherType::Contra,
    ] {
        let mut voucher = admitted_payload().vouchers.remove(0);
        voucher.voucher_type = voucher_type.clone();
        voucher.voucher_number = None;
        let line = ImportLedgerLine {
            binding: LedgerBinding::Unbound,
            cash_in_hand_ledgers: Some(Vec::new()),
            on_account_approved: Some(Vec::new()),
            statement: None,
            withdrawn_skips: None,
            endpoint_origin: None,
            identity_scheme: None,
            amends_batch_id: None,
            batch_id: "batch-bank".into(),
            company_guid: GUID.into(),
            company: None,
            txn_ids: vec![voucher.bridge_txn_id.clone()],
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
            vouchers: vec![voucher.clone()],
        };
        let mut entries = voucher
            .entries
            .iter()
            .map(|entry| ReadEntry {
                ledger: entry.ledger.clone(),
                amount: entry.amount.signed_lexeme(&entry.side),
                is_deemed_positive: entry.side.tally_positive().into(),
            })
            .collect::<Vec<_>>();
        entries.reverse();
        let observed = vec![ReadVoucher {
            remote_id: Some("remote-bank".into()),
            guid: Some("guid-bank".into()),
            master_id: Some("41".into()),
            alter_id: Some(63),
            date: bridge_tally_core::TallyDate::parse(voucher.date.as_str()).unwrap(),
            voucher_type: Some(voucher_type.as_str().into()),
            // What Bridge writes for this voucher: its narration, then its tag.
            narration: Some(
                format!(
                    "{} [BRIDGE:{}]",
                    voucher.narration.as_deref().unwrap_or(""),
                    voucher.bridge_txn_id
                )
                .trim()
                .to_string(),
            ),
            // Tally's own number, which Bridge never sent and must not compare.
            voucher_number: Some("463".into()),
            cancelled: Some(false),
            optional: Some(false),
            effective_date: None,
            entries,
        }];
        let result = verify_observed_batch(&line, &observed).unwrap();
        assert_eq!(result["counts"]["posted_verified"], 1);
        assert_eq!(verification_status(&result, 1), "posted_verified");
        assert_eq!(result["duplicates"], json!([]));
        // A response without EFFECTIVEDATE still verifies, but says the written
        // effective date was not compared.
        assert_eq!(
            result["vouchers"][0]["not_observed"],
            json!(["effective_date"])
        );
        // Returned equal to DATE, as measured on 7.1 (§9.8 scoped correction).
        let mut returned = observed.clone();
        returned[0].effective_date = Some(returned[0].date.clone());
        let result = verify_observed_batch(&line, &returned).unwrap();
        assert_eq!(verification_status(&result, 1), "posted_verified");
        assert!(result["vouchers"][0].get("not_observed").is_none());
        // Returned and different: Tally rewrote it or someone edited it.
        let mut rewritten = observed.clone();
        rewritten[0].effective_date =
            Some(bridge_tally_core::TallyDate::parse("20260902").unwrap());
        let result = verify_observed_batch(&line, &rewritten).unwrap();
        assert_eq!(result["vouchers"][0]["status"], "posted_divergent");
        assert_eq!(result["vouchers"][0]["diffs"], json!(["effective_date"]));
        assert!(result["vouchers"][0].get("not_observed").is_none());

        // A Journal is written without EFFECTIVEDATE, so it is neither compared
        // nor reported missing.
        let mut journal_line = line.clone();
        journal_line.vouchers[0].voucher_type = VoucherType::Journal;
        let mut journal = rewritten.clone();
        journal[0].voucher_type = Some("Journal".into());
        let result = verify_observed_batch(&journal_line, &journal).unwrap();
        assert_eq!(verification_status(&result, 1), "posted_verified");
        journal[0].effective_date = None;
        let result = verify_observed_batch(&journal_line, &journal).unwrap();
        assert!(result["vouchers"][0].get("not_observed").is_none());
        // A readback that disagrees on the type is a different voucher, and
        // says so rather than passing on matching amounts alone.
        let mut mistyped = observed.clone();
        mistyped[0].voucher_type = Some("Journal".into());
        let result = verify_observed_batch(&line, &mistyped).unwrap();
        assert_eq!(result["counts"]["posted_verified"], 0);
        assert_ne!(verification_status(&result, 1), "posted_verified");
    }
}

/// Publish `payload`'s vouchers as a parse_bank_statement proposals file,
/// returning its id and digest as that tool would.
fn published_proposals(directory: &std::path::Path, payload: &ImportPayload) -> (String, String) {
    let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
    let document = json!({
        "schema": "bridge.bank_statement.proposals.v1",
        "proposals_id": proposals_id,
        "vouchers": payload.vouchers,
        "records": [],
    });
    let bytes = serde_json::to_vec_pretty(&document).unwrap();
    let statements = directory.join("bank-statements");
    std::fs::create_dir_all(&statements).unwrap();
    std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
    (proposals_id, sha256_hex(&bytes))
}

/// The import file without the parts every build draws afresh: its REMOTEIDs
/// and the batch marker in each narration.
fn without_batch_identity(xml: &str) -> String {
    let mut out = xml.to_string();
    for (open, close) in [("REMOTEID=\"", "\""), ("[BRIDGE:", "]")] {
        let mut kept = String::new();
        let mut rest = out.as_str();
        while let Some(start) = rest.find(open) {
            let after = &rest[start + open.len()..];
            let end = after.find(close).expect("closed identity");
            kept.push_str(&rest[..start + open.len()]);
            rest = &after[end..];
        }
        kept.push_str(rest);
        out = kept;
    }
    out
}

#[tokio::test]
async fn a_proposals_file_builds_through_tools_call_exactly_as_its_inline_vouchers_do() {
    let payload = captured_bank_payload();

    let inline_simulator = SequenceSimulator::spawn(bank_build_plans()).expect("inline plan");
    let inline_directory = tempfile::tempdir().unwrap();
    let inline = bank_server(inline_directory.path(), inline_simulator.address().port())
        .call_tool_response("build_import_xml", serde_json::to_value(&payload).unwrap())
        .await
        .value;
    let inline_result = &inline["structuredContent"]["result"];
    assert_eq!(inline_result["voucher_count"], 2, "{inline}");

    let simulator = SequenceSimulator::spawn(bank_build_plans()).expect("proposals plan");
    let directory = tempfile::tempdir().unwrap();
    let (proposals_id, digest) = published_proposals(directory.path(), &payload);
    let response = bank_server(directory.path(), simulator.address().port())
        .call_tool_response(
            "build_import_xml",
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": digest}),
        )
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 2, "{response}");
    assert_eq!(
        result["suspense_lines"],
        json!({"count": 0, "purpose_not_confirmed": 0, "unidentified": 0})
    );
    // the same request sequence was consumed, so the same admission ran
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );
    assert_eq!(
        inline_simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );

    let read = |directory: &std::path::Path, result: &Value| {
        std::fs::read_to_string(
            directory
                .join("imports")
                .join(format!("{}.xml", result["batch_id"].as_str().unwrap())),
        )
        .unwrap()
    };
    let from_proposals = read(directory.path(), result);
    assert_ne!(result["batch_id"], inline_result["batch_id"]);
    assert_eq!(
        without_batch_identity(&from_proposals),
        without_batch_identity(&read(inline_directory.path(), inline_result))
    );
    assert!(from_proposals.contains("<PARTYLEDGERNAME>Bridge Nested Debtor WR4</PARTYLEDGERNAME>"));
}

/// A cash line nobody answered has no voucher. Building the rest would leave
/// it out of the books unseen, so the proposals are refused until it is
/// answered, before any Tally read.
#[tokio::test]
async fn a_proposals_file_with_an_open_cash_question_is_refused_before_any_tally_read() {
    let directory = tempfile::tempdir().unwrap();
    // port 9: any Tally read would fail differently from the refusal below
    let server = bank_server(directory.path(), 9);
    let payload = captured_bank_payload();
    let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
    let document = json!({
        "schema": "bridge.bank_statement.proposals.v1",
        "proposals_id": proposals_id,
        "vouchers": payload.vouchers,
        "records": [{"row": 3, "disposition": "needs_answer", "cash_movement": "withdrawal"}],
    });
    let bytes = serde_json::to_vec_pretty(&document).unwrap();
    let statements = directory.path().join("bank-statements");
    std::fs::create_dir_all(&statements).unwrap();
    std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
    let response = server
        .call_tool_response(
            "build_import_xml",
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)}),
        )
        .await
        .value;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "cash_questions_open",
        "{response}"
    );
}

/// A file written before cash lines were asked holds a cash line as a suspense
/// entry nobody answered. It is refused like an open question, and a file
/// with no records at all is refused as invalid.
#[tokio::test]
async fn an_older_proposals_file_with_an_unanswered_cash_line_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), 9);
    let payload = captured_bank_payload();
    let publish = |records: Option<Value>| {
        let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
        let mut document = json!({
            "schema": "bridge.bank_statement.proposals.v1",
            "proposals_id": proposals_id,
            "vouchers": payload.vouchers,
        });
        if let Some(records) = records {
            document["records"] = records;
        }
        let bytes = serde_json::to_vec_pretty(&document).unwrap();
        let statements = directory.path().join("bank-statements");
        std::fs::create_dir_all(&statements).unwrap();
        std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
        json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)})
    };
    let code = |response: Value| {
        response["structuredContent"]["result"]["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let legacy = publish(Some(json!([{
        "row": 1, "disposition": {"voucher": "Payment"}, "party": "ATM CASH WITHDRAWAL",
        "ledger": "Suspense", "suspense": true, "bridge_txn_id": "txn-001"
    }])));
    assert_eq!(
        code(
            server
                .call_tool_response("build_import_xml", legacy)
                .await
                .value
        ),
        "cash_questions_open"
    );
    // An answer this version no longer offers, from an earlier build of this
    // work, is refused the same way.
    let stale = publish(Some(json!([{
        "row": 1, "disposition": {"voucher": "Contra"}, "party": "ATM CASH WITHDRAWAL",
        "ledger": "UBI SB", "suspense": false, "bridge_txn_id": "txn-001",
        "cash_movement": "withdrawal", "cash_answer": "other_own_bank"
    }])));
    assert_eq!(
        code(
            server
                .call_tool_response("build_import_xml", stale)
                .await
                .value
        ),
        "cash_questions_open"
    );
    let missing = publish(None);
    assert_eq!(
        code(
            server
                .call_tool_response("build_import_xml", missing)
                .await
                .value
        ),
        "proposals_file_invalid"
    );
}

/// A ledger a person named as cash in hand for a bank cash line must be one.
/// Over the captured demo masters, a bank ledger named there is refused with
/// the reserved group it really reaches, and the real cash ledger passes.
#[test]
fn a_ledger_named_as_cash_in_hand_must_reach_cash_in_hand() {
    use super::super::super::bank_statement::AnsweredCashLedger;
    let masters = observed(&captured_demo_ledger_parents(), captured_demo_groups());
    let need = |ledger: &str| AnsweredCashLedger {
        bridge_txn_id: "st-20260801-0000000000000001".into(),
        ledger: ledger.into(),
        cash_in_hand: true,
        cash_out: false,
    };
    assert_eq!(
        answered_ledger_refusals(&[need("Cash")], &masters, 200_000),
        None
    );
    let (reason, refused, omitted) = answered_ledger_refusals(
        &[
            need("Cash"),
            need("HDFC Bank Current Account"),
            need("HDFC Bank Current Account"),
        ],
        &masters,
        200_000,
    )
    .unwrap();
    assert_eq!(reason, "cash_ledger_not_cash_in_hand");
    assert_eq!(omitted, 0);
    assert_eq!(refused.len(), 1, "one row per ledger: {refused:?}");
    assert_eq!(refused[0]["requires"], "cash_in_hand");
    assert_eq!(refused[0]["state"], "cash_bank");
    assert_eq!(refused[0]["reserved_group"], "Bank Accounts");
    assert_eq!(
        refused[0]["first_bridge_txn_id"],
        "st-20260801-0000000000000001"
    );
    let party = answered_ledger_refusals(&[need("Gujarat Poly Industries")], &masters, 200_000)
        .unwrap()
        .1;
    // A ledger a non-cash answer names (a customer, drawings) passes when it
    // is outside Suspense A/c: only that group is refused for it.
    let named = AnsweredCashLedger {
        cash_in_hand: false,
        ..need("Gujarat Poly Industries")
    };
    assert_eq!(answered_ledger_refusals(&[named], &masters, 200_000), None);
    assert_eq!(party[0]["state"], "not_cash_bank");
}

/// Publish a proposals file holding `vouchers` and one business-cash record
/// naming `ledger` for `txn-001`, returning build_import_xml's arguments.
fn business_cash_proposals(
    directory: &std::path::Path,
    vouchers: Value,
    ledger: &str,
    bank_ledger: &str,
) -> Value {
    cash_answer_proposals(directory, vouchers, ledger, "business_cash", bank_ledger)
}

/// `business_cash_proposals`, with the record answered `answer`.
fn cash_answer_proposals(
    directory: &std::path::Path,
    vouchers: Value,
    ledger: &str,
    answer: &str,
    bank_ledger: &str,
) -> Value {
    let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
    let document = json!({
        "schema": "bridge.bank_statement.proposals.v2",
        "proposals_id": proposals_id,
        "bank_ledger": bank_ledger,
        "coverage": null,
        "vouchers": vouchers,
        "records": [{
            "row": 1, "disposition": {"voucher": vouchers[0]["voucher_type"]}, "party": "ATM CASH WITHDRAWAL",
            "ledger": ledger, "suspense": false, "bridge_txn_id": "txn-001",
            "cash_movement": "withdrawal", "cash_answer": answer,
            "direction": "outflow", "reversed_same_day": false
        }],
    });
    let bytes = serde_json::to_vec_pretty(&document).unwrap();
    let statements = directory.join("bank-statements");
    std::fs::create_dir_all(&statements).unwrap();
    std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
    json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)})
}

/// Through the tool: a business-cash answer naming a bank ledger is refused
/// at the first group read, before any file is written, with the group it
/// really reaches. The captured catalogue's `WR2 Sales` is rewritten under
/// Bank Accounts for this test only (the served group snapshot holds that
/// reserved group); that exercises Bridge's own refusal and is no evidence of
/// what Tally does.
#[tokio::test]
async fn a_business_cash_answer_naming_a_bank_ledger_is_refused_at_build() {
    let plans = bank_build_plans()[..18]
        .iter()
        .cloned()
        .map(|mut plan| {
            if let Fixture::SyntheticXml(body) = &plan.fixture {
                if body.contains("<LEDGER NAME=\"WR2 Sales\"") {
                    let moved = body.replace(
                        "<PARENT TYPE=\"String\">Sales Accounts</PARENT>",
                        "<PARENT TYPE=\"String\">Bank Accounts</PARENT>",
                    );
                    assert_ne!(&moved, body, "the rewrite must apply");
                    plan.fixture = Fixture::SyntheticXml(moved);
                }
            }
            plan
        })
        .collect::<Vec<_>>();
    let simulator = SequenceSimulator::spawn(plans).expect("refusal plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let contra = json!([{"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Contra",
        "entries":[{"ledger":"WR2 Sales","amount":"12.50","side":"Dr"},
                   {"ledger":"Cash","amount":"12.50","side":"Cr"}]}]);
    let args = business_cash_proposals(directory.path(), contra, "WR2 Sales", "Cash");
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "cash_ledger_not_cash_in_hand");
    assert_eq!(result["refused_ledgers_omitted"], 0);
    let refused = result["refused_ledgers"].as_array().unwrap();
    assert_eq!(refused.len(), 1);
    let ledger = &refused[0]["ledger"];
    assert!(
        ledger == "WR2 Sales" || marked(ledger) == Some("WR2 Sales"),
        "{ledger}"
    );
    assert_eq!(refused[0]["state"], "cash_bank");
    assert_eq!(refused[0]["reserved_group"], "Bank Accounts");
    assert_eq!(refused[0]["first_bridge_txn_id"], "txn-001");
    assert!(!directory.path().join("imports").exists());
    assert_eq!(simulator.finish().expect("requests").len(), 18);
}

/// #815: the ledger a business-cash answer named is recorded on the batch the
/// build writes, with its voucher, so a post can check it again before approval
/// and in the queue. The captured catalogue's `WR2 Sales` is moved under Bank
/// Accounts for this test only, as above, so the Contra's other leg is a bank.
/// An owner's-use answer names no cash-in-hand ledger, so its batch records none.
#[tokio::test]
async fn a_cash_answer_records_only_a_cash_in_hand_ledger_on_the_built_batch() {
    let plans = bank_build_plans()
        .into_iter()
        .map(|mut plan| {
            if let Fixture::SyntheticXml(body) = &plan.fixture {
                if body.contains("<LEDGER NAME=\"WR2 Sales\"") {
                    let moved = body.replace(
                        "<PARENT TYPE=\"String\">Sales Accounts</PARENT>",
                        "<PARENT TYPE=\"String\">Bank Accounts</PARENT>",
                    );
                    assert_ne!(&moved, body, "the rewrite must apply");
                    plan.fixture = Fixture::SyntheticXml(moved);
                }
            }
            plan
        })
        .collect::<Vec<_>>();
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let contra = json!([{"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Contra",
        "entries":[{"ledger":"Cash","amount":"12.50","side":"Dr"},
                   {"ledger":"WR2 Sales","amount":"12.50","side":"Cr"}]}]);
    let args = business_cash_proposals(directory.path(), contra, "Cash", "WR2 Sales");
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 1, "{response}");
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    assert_eq!(
        serde_json::to_value(&saved.cash_in_hand_ledgers).unwrap(),
        json!([{"bridge_txn_id":"txn-001","ledger":"Cash"}])
    );
    // a cash answer's Contra is a Contra row of the statement's facts too
    let facts: super::statement_facts::StatementFacts =
        serde_json::from_value(saved.statement.clone().expect("a version 2 file's facts")).unwrap();
    assert_eq!(
        facts
            .contra_rows
            .iter()
            .map(|row| row.bridge_txn_id.as_str())
            .collect::<Vec<_>>(),
        ["txn-001"]
    );
    assert!(facts.skip_rows.is_empty());

    // The captured Payment, answered owner's use: its debtor is a named ledger
    // the build checks, but not one that must reach Cash-in-Hand.
    let simulator = SequenceSimulator::spawn(bank_build_plans()).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let payment = serde_json::to_value(&captured_bank_payload().vouchers[..1]).unwrap();
    let args = cash_answer_proposals(
        directory.path(),
        payment,
        "Bridge Nested Debtor WR4",
        "owner_use",
        "Cash",
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 1, "{response}");
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    assert_eq!(saved.cash_in_hand_ledgers, Some(Vec::new()));
}

/// #1761: cash withdrawn and paid straight to someone builds as the row's
/// Contra into cash and a cash Payment to the payee, in one batch. Both cash
/// legs and the payee are checked against the book's groups and the cash
/// ledger is recorded for both vouchers; only the Contra, which has the bank
/// leg, is a Contra row of the statement's facts. `WR2 Sales` stands in for the
/// bank, moved under Bank Accounts for this test only, as above.
#[tokio::test]
async fn cash_paid_to_someone_builds_its_contra_and_its_cash_payment_in_one_batch() {
    let plans = bank_build_plans()
        .into_iter()
        .map(|mut plan| {
            if let Fixture::SyntheticXml(body) = &plan.fixture {
                if body.contains("<LEDGER NAME=\"WR2 Sales\"") {
                    let moved = body.replace(
                        "<PARENT TYPE=\"String\">Sales Accounts</PARENT>",
                        "<PARENT TYPE=\"String\">Bank Accounts</PARENT>",
                    );
                    assert_ne!(&moved, body, "the rewrite must apply");
                    plan.fixture = Fixture::SyntheticXml(moved);
                }
            }
            plan
        })
        .collect::<Vec<_>>();
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let payee = "Bridge Nested Debtor WR4";
    let vouchers = json!([
        {"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Contra",
         "entries":[{"ledger":"Cash","amount":"12.50","side":"Dr"},
                    {"ledger":"WR2 Sales","amount":"12.50","side":"Cr"}]},
        {"bridge_txn_id":"txn-001-cash","date":"2026-09-01","voucher_type":"Payment",
         "entries":[{"ledger":payee,"amount":"12.50","side":"Dr"},
                    {"ledger":"Cash","amount":"12.50","side":"Cr"}]}]);
    let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
    let document = json!({
        "schema": "bridge.bank_statement.proposals.v2",
        "proposals_id": proposals_id,
        "bank_ledger": "WR2 Sales",
        "coverage": null,
        "vouchers": vouchers,
        "records": [{
            "row": 1, "disposition": {"voucher": "Contra"}, "party": "ATM CASH WITHDRAWAL",
            "ledger": "Cash", "suspense": false, "bridge_txn_id": "txn-001",
            "cash_movement": "withdrawal", "cash_answer": "paid_to_someone",
            "paid_to": {"ledger": payee, "bridge_txn_id": "txn-001-cash", "over_cash_limit": false},
            "direction": "outflow", "reversed_same_day": false
        }],
    });
    let bytes = serde_json::to_vec_pretty(&document).unwrap();
    let statements = directory.path().join("bank-statements");
    std::fs::create_dir_all(&statements).unwrap();
    std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
    let args = json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)});
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 2, "{response}");
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    assert_eq!(
        serde_json::to_value(&saved.cash_in_hand_ledgers).unwrap(),
        json!([{"bridge_txn_id":"txn-001","ledger":"Cash"},
               {"bridge_txn_id":"txn-001-cash","ledger":"Cash"}])
    );
    let facts: super::statement_facts::StatementFacts =
        serde_json::from_value(saved.statement.clone().expect("a version 2 file's facts")).unwrap();
    assert_eq!(
        facts
            .contra_rows
            .iter()
            .map(|row| row.bridge_txn_id.as_str())
            .collect::<Vec<_>>(),
        ["txn-001"]
    );
    simulator.finish().expect("requests");
}

/// A deposit from the cash box, through the build, on a book of `balance` as
/// Tally signs it. `WR2 Sales` is rewritten under Bank Accounts for the test.
async fn deposit_build(balance: &str, built: bool) -> (Server, Value, tempfile::TempDir) {
    let cycle = import_family_cycle_plans();
    // The captured licensed list, as the read profile needs, under the number
    // this cycle's company carries.
    let company = match &mode_tests::licensed_import_probe()[1].fixture {
        Fixture::SyntheticXml(body) => body.replace("> 100004<", "> 1<"),
        other => panic!("the company answer is synthetic: {other:?}"),
    };
    let mut plans = bank_build_plans()
        .into_iter()
        .map(|mut plan| {
            if let Fixture::SyntheticXml(body) = &plan.fixture {
                if body.contains("<LEDGER NAME=\"WR2 Sales\"") {
                    let moved = body.replace(
                        "<PARENT TYPE=\"String\">Sales Accounts</PARENT>",
                        "<PARENT TYPE=\"String\">Bank Accounts</PARENT>",
                    );
                    plan.fixture = Fixture::SyntheticXml(moved);
                }
            }
            plan
        })
        .collect::<Vec<_>>();
    let rest = plans.split_off(THROUGH_BANK_NUMBERING);
    plans.extend(super::cash_projection::tests::cash_book_plans(
        CAPTURED_GUID,
        "1",
        &company,
        balance,
    ));
    if built {
        plans.extend(cycle[10..16].to_vec());
        plans.extend(rest);
    }
    let simulator = SequenceSimulator::spawn(plans).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let deposit = json!([{"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Contra",
        "entries":[{"ledger":"WR2 Sales","amount":"12.50","side":"Dr"},
                   {"ledger":"Cash","amount":"12.50","side":"Cr"}]}]);
    let args = cash_answer_proposals(
        directory.path(),
        deposit,
        "Cash",
        "own_cash_box",
        "WR2 Sales",
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    (server, response, directory)
}

/// The names `mcp-v0.7.0` reads a batch's ledger binding from: its
/// `ImportLedgerLine` at the tag (`fcfb5ff6`, `agent_import.rs:479`). It
/// reads no `cash_projection`, and its post refuses a batch where it finds no
/// binding as built before one (`agent_import_post.rs:811` there).
const MCP_V0_7_0_BINDING_NAMES: [&str; 3] = [
    "ledger_identities_3",
    "ledger_identities_2",
    "ledger_identities",
];

/// The journal line of a deposit from the cash box holds its binding only
/// under a name `mcp-v0.7.0` does not read, so that release refuses to post
/// the deposit instead of posting it without checking its cash book. A Sales
/// or release line stays one it reads (the `mcp_v0_7_0` floor tests).
#[tokio::test]
async fn a_deposit_from_the_cash_box_builds_on_the_projected_book_and_records_it() {
    let (server, response, directory) = deposit_build("-20.00", true).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 1, "{response}");
    let projection = &result["cash_projection"];
    assert_eq!(projection["from"], "20260901", "{response}");
    assert_eq!(projection["to"], "20270331", "{response}");
    let low = &projection["lowest_day_end_after_deposits"][0];
    assert_eq!(low["ledger"], "Cash", "{response}");
    assert_eq!(low["balance"], "7.5", "{response}");
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    assert_eq!(
        saved.binding.cash_projection().cloned(),
        Some(super::cash_projection::tests::unmoved_book_record("-20.00"))
    );
    let journal =
        std::fs::read_to_string(directory.path().join("agent-import-ledger.jsonl")).unwrap();
    let lines = journal.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 1, "{journal}");
    let line: Value = serde_json::from_str(lines[0]).unwrap();
    for name in MCP_V0_7_0_BINDING_NAMES {
        assert!(line.get(name).is_none(), "{name}: {line}");
    }
    assert_eq!(
        line["ledger_identities_4"].as_array().map(Vec::len),
        saved.binding.ledgers().map(<[_]>::len),
        "{line}"
    );
    assert!(line["cash_projection"].is_object(), "{line}");
}

#[tokio::test]
async fn a_deposit_the_book_cannot_carry_writes_no_file() {
    let (server, response, _directory) = deposit_build("-5.00", false).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["reason"], "cash_projection_negative", "{response}");
    assert_eq!(result["date"], "20260901", "{response}");
    assert_eq!(result["balance"], "-7.5", "{response}");
    let files = fs::read_dir(server.imports_dir().unwrap())
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().ends_with(".xml")
        })
        .count();
    assert_eq!(files, 0, "{response}");
}

#[tokio::test]
async fn a_book_already_below_zero_is_refused_as_that() {
    let (_server, response, _directory) = deposit_build("5.00", false).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["reason"], "cash_book_already_negative", "{response}");
    assert_eq!(result["balance"], "-5", "{response}");
}

/// The requirement binds the voucher actually built: a record naming Cash for
/// a line whose voucher is not a Contra debiting Cash is refused before any
/// Tally read.
#[tokio::test]
async fn a_business_cash_record_that_does_not_match_its_voucher_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    // port 9: any Tally read would fail differently from the refusal below
    let server = bank_server(directory.path(), 9);
    let payment = serde_json::to_value(captured_bank_payload().vouchers).unwrap();
    let args = business_cash_proposals(directory.path(), payment, "Cash", "Cash");
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "proposals_file_invalid",
        "{response}"
    );
}

/// Only dont_know may post a cash line to suspense, where it is tagged and
/// listed. An owner's-use answer naming a ledger under Suspense A/c would post
/// there untagged, so build refuses it with the group reached. The captured
/// catalogue's `WR2 Sales` is moved under Suspense A/c for this test only (the
/// served group snapshot holds that reserved group); that exercises Bridge's
/// own refusal and is no evidence of what Tally does.
#[tokio::test]
async fn a_cash_answer_naming_a_suspense_group_ledger_is_refused_at_build() {
    let plans = bank_build_plans()[..18]
        .iter()
        .cloned()
        .map(|mut plan| {
            if let Fixture::SyntheticXml(body) = &plan.fixture {
                if body.contains("<LEDGER NAME=\"WR2 Sales\"") {
                    let moved = body.replace(
                        "<PARENT TYPE=\"String\">Sales Accounts</PARENT>",
                        "<PARENT TYPE=\"String\">Suspense A/c</PARENT>",
                    );
                    assert_ne!(&moved, body, "the rewrite must apply");
                    plan.fixture = Fixture::SyntheticXml(moved);
                }
            }
            plan
        })
        .collect::<Vec<_>>();
    let simulator = SequenceSimulator::spawn(plans).expect("refusal plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let payment = json!([{"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Payment",
        "entries":[{"ledger":"WR2 Sales","amount":"12.50","side":"Dr"},
                   {"ledger":"Cash","amount":"12.50","side":"Cr"}]}]);
    let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
    let document = json!({
        "schema": "bridge.bank_statement.proposals.v1",
        "proposals_id": proposals_id,
        "vouchers": payment,
        "records": [{
            "row": 1, "disposition": {"voucher": "Payment"}, "party": "ATM CASH WITHDRAWAL",
            "ledger": "WR2 Sales", "suspense": false, "bridge_txn_id": "txn-001",
            "cash_movement": "withdrawal", "cash_answer": "owner_use"
        }],
    });
    let bytes = serde_json::to_vec_pretty(&document).unwrap();
    let statements = directory.path().join("bank-statements");
    std::fs::create_dir_all(&statements).unwrap();
    std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
    let response = server
        .call_tool_response(
            "build_import_xml",
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)}),
        )
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "cash_answer_ledger_in_suspense");
    let refused = result["refused_ledgers"].as_array().unwrap();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0]["requires"], "not_suspense");
    assert_eq!(refused[0]["reserved_group"], "Suspense A/c");
    assert!(!directory.path().join("imports").exists());
    assert_eq!(simulator.finish().expect("requests").len(), 18);
}

/// The build result counts every voucher a bank import sent to suspense, by
/// the tag in its narration, and no other.
#[test]
fn a_build_counts_every_tagged_suspense_voucher_by_tag() {
    let mut payload = captured_bank_payload();
    let tags = bridge_bank_statement::proposals::SUSPENSE_TAGS;
    assert_eq!(payload.vouchers.len(), 2);
    let counted = |payload: &ImportPayload| {
        let counted = tagged_suspense_vouchers(&payload.vouchers);
        (
            counted["count"].as_u64().unwrap(),
            counted["purpose_not_confirmed"].as_u64().unwrap(),
            counted["unidentified"].as_u64().unwrap(),
        )
    };
    payload.vouchers[0].narration = Some(format!("ATM CASH WITHDRAWAL | ACC | {}", tags[0]));
    payload.vouchers[1].narration = Some("NEFT from Northwind Traders | ACC".into());
    assert_eq!(counted(&payload), (1, 1, 0));
    // The unidentified tag counts only with the voucher's own ledger after it.
    payload.vouchers[1].narration = Some(format!("from UNRESOLVED | ACC | {} Suspense", tags[1]));
    assert_eq!(counted(&payload), (1, 1, 0));
    payload.vouchers[1].narration = Some(format!("from UNRESOLVED | ACC | {} WR2 Sales", tags[1]));
    assert_eq!(counted(&payload), (2, 1, 1));
    // A tag's text anywhere but the end marks nothing: an account label.
    payload.vouchers[1].narration = Some(format!("NEFT | {} | 01-Sep", tags[0]));
    assert_eq!(counted(&payload), (1, 1, 0));
    payload.vouchers[0].narration = None;
    payload.vouchers[1].narration = None;
    assert_eq!(counted(&payload), (0, 0, 0));
}

#[tokio::test]
async fn a_proposals_file_changed_since_its_parse_is_refused_before_any_tally_read() {
    let directory = tempfile::tempdir().unwrap();
    // port 9: any Tally read would fail differently from the refusals below
    let server = bank_server(directory.path(), 9);
    let payload = captured_bank_payload();
    let (proposals_id, digest) = published_proposals(directory.path(), &payload);
    let path = directory
        .path()
        .join("bank-statements")
        .join(format!("{proposals_id}.json"));
    let code = |response: Value| {
        response["structuredContent"]["result"]["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };

    let mut edited = std::fs::read(&path).unwrap();
    let at = edited
        .windows(5)
        .position(|window| window == b"12.50")
        .unwrap();
    edited[at..at + 5].copy_from_slice(b"99.50");
    std::fs::write(&path, &edited).unwrap();
    let args = json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": digest});
    assert_eq!(
        code(
            server
                .call_tool_response("build_import_xml", args.clone())
                .await
                .value
        ),
        "proposals_changed"
    );

    for (arguments, expected) in [
        (
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id}),
            "proposals_sha256_required",
        ),
        (
            json!({"company_guid": CAPTURED_GUID, "proposals_sha256": digest}),
            "proposals_id_required",
        ),
        (json!({"company_guid": CAPTURED_GUID}), "vouchers_required"),
        (
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": digest,
                "vouchers": serde_json::to_value(&payload).unwrap()["vouchers"]}),
            "proposals_id_with_vouchers",
        ),
        (
            json!({"company_guid": CAPTURED_GUID, "proposals_id": format!("statement-{}", uuid::Uuid::new_v4()),
                "proposals_sha256": digest}),
            "proposals_not_found",
        ),
        // exactly the published length, so only the resolver's own check can refuse it
        (
            json!({"company_guid": CAPTURED_GUID, "proposals_id": "statement-../../../imports/0000000000000000000",
                "proposals_sha256": digest}),
            "argument_invalid:proposals_id",
        ),
        (
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id,
                "proposals_sha256": digest.to_uppercase()}),
            "argument_invalid:proposals_sha256",
        ),
    ] {
        assert_eq!(
            code(
                server
                    .call_tool_response("build_import_xml", arguments)
                    .await
                    .value
            ),
            expected
        );
    }

    // a file with the right digest but not this tool's schema or id
    let foreign = json!({"schema": "something.else", "proposals_id": proposals_id, "vouchers": []});
    let bytes = serde_json::to_vec(&foreign).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let args = json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)});
    assert_eq!(
        code(
            server
                .call_tool_response("build_import_xml", args)
                .await
                .value
        ),
        "proposals_file_invalid"
    );

    // a link to a file elsewhere is not a file this tool published
    #[cfg(unix)]
    {
        let elsewhere = directory.path().join("elsewhere.json");
        std::fs::write(&elsewhere, &edited).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        let args = json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id,
                          "proposals_sha256": sha256_hex(&edited)});
        assert_eq!(
            code(
                server
                    .call_tool_response("build_import_xml", args)
                    .await
                    .value
            ),
            "proposals_file_unreadable"
        );
    }
}

#[test]
fn an_amendment_is_admitted_through_tools_call_argument_validation() {
    let batch = format!("bridge-{}", uuid::Uuid::new_v4());
    let args = |amends: &str| {
        json!({"company_guid": CAPTURED_GUID, "amends_batch_id": amends,
               "vouchers": serde_json::to_value(captured_bank_payload()).unwrap()["vouchers"]})
    };
    // this was argument_invalid:amends_batch_id for every value before the
    // validator knew the pattern the schema publishes
    assert_eq!(
        crate::agent::catalog::validate_tool_arguments("build_import_xml", &args(&batch)),
        Ok(())
    );
    for malformed in [
        batch.to_uppercase(),
        format!("bridge-{}", uuid::Uuid::nil()),
        batch.replace("bridge-", "batch-"),
        format!("{batch}0"),
    ] {
        assert_eq!(
            crate::agent::catalog::validate_tool_arguments("build_import_xml", &args(&malformed)),
            Err("argument_invalid:amends_batch_id".to_string()),
            "{malformed}"
        );
    }
}

/// Statement PDF → `parse_bank_statement` → `build_import_xml` by
/// `proposals_id`, both through tool dispatch. The synthetic statement is
/// mapped onto ledgers the captured catalogue holds: `Cash` as the bank and a
/// captured debtor as suspense, so every row is admitted by the same
/// cash/bank rules a real statement meets.
#[tokio::test]
#[ignore = "needs PDFium: set BRIDGE_PDFIUM_LIBRARY and run with --ignored"]
async fn a_parsed_statement_builds_an_import_file_by_proposals_id() {
    assert!(std::env::var_os("BRIDGE_PDFIUM_LIBRARY").is_some());
    let directory = tempfile::tempdir().unwrap();
    let statement = directory.path().join("statement.pdf");
    std::fs::copy(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("crates/bridge-bank-statement/tests/fixtures/hdfc-synthetic.pdf"),
        &statement,
    )
    .unwrap();
    let password = directory.path().join("statement.password");
    std::fs::write(&password, "synthetic-user-4321\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&password, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let data = directory.path().join("agent");
    std::fs::create_dir_all(&data).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    // The captured book's only money ledger is Cash, under Cash-in-Hand, which a
    // statement file's bank ledger may not be: Cash is moved under Bank Accounts
    // in the replayed catalogue for this test only.
    let simulator = SequenceSimulator::spawn(bank_plans_moving(
        "Cash",
        "Cash-in-Hand",
        "Bank Accounts",
        None,
    ))
    .expect("bank build plan");
    let server = bank_server(&data, simulator.address().port());

    let parsed = server
        .call_tool_response(
            "parse_bank_statement",
            json!({
                "statement_path": statement.to_str().unwrap(),
                "password_file": password.to_str().unwrap(),
                "bank": "hdfc", "account_label": "Synthetic CA xx4321",
                "opening_balance": "1,000.00", "closing_balance": "1,02,200.00",
                "total_debits": "8,800.00", "total_credits": "1,10,000.00",
                "bank_ledger": "Cash", "suspense_ledger": "Bridge Nested Debtor WR4"
            }),
        )
        .await
        .value;
    let summary = &parsed["structuredContent"]["result"];
    assert_eq!(summary["vouchers"], 6, "{parsed}");

    let built = server
        .call_tool_response(
            "build_import_xml",
            json!({"company_guid": CAPTURED_GUID,
                   "proposals_id": summary["proposals_id"],
                   "proposals_sha256": summary["sha256"]}),
        )
        .await
        .value;
    let result = &built["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 6, "{built}");
    // The suspense ledger named here is a debtor, in an established group other
    // than Suspense A/c.
    let warnings = result["statement_ledger_warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{built}");
    assert_eq!(
        warnings[0]["code"],
        "suspense_ledger_outside_suspense_group"
    );
    let xml = std::fs::read_to_string(
        data.join("imports")
            .join(format!("{}.xml", result["batch_id"].as_str().unwrap())),
    )
    .unwrap();
    assert_eq!(xml.matches("VCHTYPE=\"Payment\"").count(), 4);
    assert_eq!(xml.matches("VCHTYPE=\"Receipt\"").count(), 2);
    // the 12-digit reference a cell wrap split in the PDF reaches the narration whole
    assert!(
        xml.contains("UPI 612345678901 from NORTHWIND TRADERS"),
        "{xml}"
    );
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );
}

#[test]
fn the_verification_read_fetches_the_effective_date_and_not_the_party() {
    let request = render_import_verification_read(
        &ValidatedCompanyName::new("Synthetic Book").expect("a valid company name"),
        &crate::agent::tally_date("20260901"),
        &crate::agent::tally_date("20260901"),
    );
    let fetch = request
        .split_once("<FETCH>")
        .and_then(|(_, rest)| rest.split_once("</FETCH>"))
        .map(|(fetch, _)| fetch.split(',').collect::<Vec<_>>())
        .unwrap();
    assert!(fetch.contains(&"EFFECTIVEDATE"));
    // Read back on 7.1, PARTYLEDGERNAME held a bank ledger rather than the
    // written counterparty (§9.8 scoped correction): comparing it would refuse
    // every legitimate bank voucher.
    assert!(!fetch.contains(&"PARTYLEDGERNAME"));
}

/// A bank voucher of any number of entries, each `(ledger, amount, side)`.
fn multi_entry_batch(voucher_type: &str, entries: &[(&str, &str, &str)]) -> ImportPayload {
    let wire: ImportPayload<String> =
        serde_json::from_value(json!({"company_guid":AARAV_GUID,"vouchers":[
            {"bridge_txn_id":"txn-multi","date":"2026-09-01","voucher_type":voucher_type,
             "entries":entries.iter().map(|(ledger, amount, side)| json!({
                 "ledger":ledger,"amount":amount,"side":side})).collect::<Vec<_>>()}
        ]}))
        .expect("multi-entry batch");
    saved(&wire)
}

/// bridge#466, owner decision 2026-09-22: every leg of a
/// multi-entry Payment, Receipt or Contra is classified, not only the first on
/// each side. A money ledger at any counterparty position is a disguised
/// Contra and is refused; the money side may carry several money ledgers.
#[test]
fn every_leg_of_a_multi_entry_bank_voucher_is_classified() {
    let masters = observed(&captured_demo_ledger_parents(), captured_demo_groups());
    let bank = "HDFC Bank Current Account";
    let admitted = [
        // One bank payment settling two suppliers.
        (
            "Payment",
            vec![
                ("Gujarat Poly Industries", "600.00", "Dr"),
                ("Kohinoor Fabrics", "400.00", "Dr"),
                (bank, "1000.00", "Cr"),
            ],
        ),
        // One deposit covering two customers, credited in either order.
        (
            "Receipt",
            vec![
                (bank, "1000.00", "Dr"),
                ("Amrut Beverages", "250.00", "Cr"),
                ("Balaji Traders", "750.00", "Cr"),
            ],
        ),
        // A Payment funded by two bank accounts.
        (
            "Payment",
            vec![
                ("Office Rent", "1000.00", "Dr"),
                (bank, "400.00", "Cr"),
                ("ICICI Bank CA 4471", "600.00", "Cr"),
            ],
        ),
        // The same money ledger twice on its side.
        (
            "Receipt",
            vec![
                (bank, "500.00", "Dr"),
                (bank, "500.00", "Dr"),
                ("Amrut Beverages", "1000.00", "Cr"),
            ],
        ),
        // A Contra across three money ledgers.
        (
            "Contra",
            vec![
                ("Cash", "300.00", "Dr"),
                ("Petty Cash", "200.00", "Dr"),
                (bank, "500.00", "Cr"),
            ],
        ),
    ];
    for (voucher_type, entries) in &admitted {
        let refusals =
            cash_bank_refusals(&multi_entry_batch(voucher_type, entries), &masters, 200_000);
        assert!(refusals.ledgers.is_empty(), "{voucher_type} {entries:?}");
    }
    let refused = [
        // Money in the SECOND counterparty position: a disguised Contra.
        (
            "Payment",
            vec![
                ("Gujarat Poly Industries", "600.00", "Dr"),
                ("Cash", "400.00", "Dr"),
                (bank, "1000.00", "Cr"),
            ],
            "Cash",
            "not_cash_bank",
        ),
        (
            "Receipt",
            vec![
                (bank, "1000.00", "Dr"),
                ("Amrut Beverages", "250.00", "Cr"),
                ("Petty Cash", "750.00", "Cr"),
            ],
            "Petty Cash",
            "not_cash_bank",
        ),
        // A non-money ledger in the second money position.
        (
            "Payment",
            vec![
                ("Office Rent", "1000.00", "Dr"),
                (bank, "400.00", "Cr"),
                ("Salaries", "600.00", "Cr"),
            ],
            "Salaries",
            "cash_bank",
        ),
        // A party at the third leg of a Contra.
        (
            "Contra",
            vec![
                ("Cash", "300.00", "Dr"),
                ("Amrut Beverages", "200.00", "Dr"),
                (bank, "500.00", "Cr"),
            ],
            "Amrut Beverages",
            "cash_bank",
        ),
    ];
    for (voucher_type, entries, ledger, requires) in &refused {
        let refusals =
            cash_bank_refusals(&multi_entry_batch(voucher_type, entries), &masters, 200_000);
        assert!(
            refusals
                .ledgers
                .iter()
                .any(
                    |leg| leg["ledger"]["$bridge_agent_party_name"] == json!(ledger)
                        && leg["requires"] == json!(requires)
                ),
            "{voucher_type}: expected {ledger} refused as {requires}, got {:?}",
            refusals.ledgers
        );
    }
}

/// bridge#466, owner decision 2026-09-22: PARTYLEDGERNAME is the
/// first counterparty entry in the voucher's own order.
#[test]
fn a_shared_voucher_names_its_first_counterparty_as_the_party() {
    let bank = "HDFC Bank Current Account";
    for (voucher_type, entries, party) in [
        (
            "Receipt",
            vec![
                (bank, "1000.00", "Dr"),
                ("Balaji Traders", "750.00", "Cr"),
                ("Amrut Beverages", "250.00", "Cr"),
            ],
            "Balaji Traders",
        ),
        (
            "Payment",
            vec![
                ("Kohinoor Fabrics", "400.00", "Dr"),
                (bank, "1000.00", "Cr"),
                ("Gujarat Poly Industries", "600.00", "Dr"),
            ],
            "Kohinoor Fabrics",
        ),
    ] {
        let batch = multi_entry_batch(voucher_type, &entries);
        let xml = render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &batch.vouchers,
            "bridge-466-party",
        );
        assert_eq!(
            xml.matches("<PARTYLEDGERNAME>").count(),
            1,
            "{voucher_type}"
        );
        assert!(
            xml.contains(&format!("<PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>")),
            "{voucher_type}: {xml}"
        );
    }
    // A Contra names no party, however many entries it has.
    let contra = multi_entry_batch(
        "Contra",
        &[
            ("Cash", "300.00", "Dr"),
            ("Petty Cash", "200.00", "Dr"),
            (bank, "500.00", "Cr"),
        ],
    );
    let xml = render_import_xml(
        &crate::synthetic_company_name("Synthetic Accounts"),
        &contra.vouchers,
        "bridge-466-contra",
    );
    assert!(!xml.contains("PARTYLEDGERNAME"));
}

/// verify_import pairs entries as a sorted multiset, so a multi-entry voucher
/// with a repeated ledger pairs entry for entry, and a missing or merged entry
/// does not pair.
#[test]
fn a_multi_entry_voucher_with_a_repeated_ledger_pairs_as_a_multiset() {
    let bank = "HDFC Bank Current Account";
    let batch = multi_entry_batch(
        "Receipt",
        &[
            (bank, "500.00", "Dr"),
            (bank, "500.00", "Dr"),
            ("Amrut Beverages", "1000.00", "Cr"),
        ],
    );
    let expected = expected_entry_fingerprint(&batch.vouchers[0]);
    let read = |entries: &[(&str, &str, &str)]| ReadVoucher {
        entries: entries
            .iter()
            .map(|(ledger, amount, positive)| ReadEntry {
                ledger: ledger.to_string(),
                amount: amount.to_string(),
                is_deemed_positive: positive.to_string(),
            })
            .collect(),
        ..serde_json::from_value(json!({"date": "20260901", "amounts": []})).unwrap()
    };
    let separate = read(&[
        ("Amrut Beverages", "1000.00", "No"),
        (bank, "-500.00", "Yes"),
        (bank, "-500.00", "Yes"),
    ]);
    assert_eq!(actual_entry_fingerprint(&separate), expected);
    let merged = read(&[
        ("Amrut Beverages", "1000.00", "No"),
        (bank, "-1000.00", "Yes"),
    ]);
    assert_ne!(actual_entry_fingerprint(&merged), expected);
}

// bridge#626 through the tools, over the captured `BRIDGE SHAPE LAB` catalogue,
// which holds a ledger stored as `CRLF Supplier` plus CR LF.

fn captured_shape_lab_catalogue() -> String {
    crate::agent::agent_import::tests::with_bill_wise_flags(
        &utf16le(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/native-shape-lab-ledger-catalogue-v2.utf16le.xml"
        )),
        &[],
    )
}

/// The captured catalogue with `Chem Supplier 4` renamed `CRLF Supplier`, so
/// the captured CR LF ledger gains a twin that differs from it only by that
/// line break. This is a
/// test-local rewrite of captured bytes: it exercises Bridge's own refusal, and
/// is no evidence of what Tally does with such a pair.
fn shape_lab_catalogue_with_folded_twin() -> String {
    let captured = captured_shape_lab_catalogue();
    assert_eq!(
        captured.matches("Chem Supplier 4").count(),
        2,
        "name and NAME.LIST"
    );
    let twinned = captured.replace("Chem Supplier 4", "CRLF Supplier");
    assert_eq!(twinned.matches("CRLF Supplier").count(), 4);
    twinned
}

/// #626, P1: a pair is admitted only on the shape it was posted on (§9.4e): a
/// Payment with the ledger on its debit side alone and off bill-wise. The rest
/// keeps the refusal, for either spelling of the pair.
#[test]
fn a_line_break_pair_is_admitted_on_the_measured_shape_alone() {
    const COMPANY: &str = "BRIDGE SHAPE LAB";
    let catalogue_of = |xml: String| {
        crate::tally::standard_ledger_catalog::parse_import_ledger_catalog_response(
            &xml,
            COMPANY,
            SHAPE_LAB_GUID,
        )
        .unwrap()
    };
    let flat = catalogue_of(shape_lab_catalogue_with_folded_twin());
    let bill_wise = catalogue_of(crate::agent::agent_import::tests::with_bill_wise_flags(
        &shape_lab_catalogue_with_folded_twin(),
        &["CRLF Supplier", "CRLF Supplier\r\n"],
    ));
    for pair in ["CRLF Supplier", "CRLF Supplier\r\n"] {
        let requested = vec![pair.to_string(), "Cash".to_string()];
        let admitted =
            |batch: &ImportPayload, catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2| {
                let twins = folded_twins(
                    &requested,
                    catalogue.catalog().parents(),
                    catalogue.catalog().aliases(),
                );
                assert_eq!(twins.len(), 1, "{pair:?}");
                twins[0]
                    .admitted_pair(&requested, &batch.vouchers, catalogue)
                    .is_some()
            };
        let debit = [(pair, "1.00", "Dr"), ("Cash", "1.00", "Cr")];
        let credit = [("Cash", "1.00", "Dr"), (pair, "1.00", "Cr")];
        assert!(admitted(&multi_entry_batch("Payment", &debit), &flat));
        // The party of a Receipt, and the money leg of a Payment.
        assert!(!admitted(&multi_entry_batch("Receipt", &credit), &flat));
        assert!(!admitted(&multi_entry_batch("Payment", &credit), &flat));
        // Both sides of one Payment.
        let both = [
            (pair, "1.00", "Dr"),
            (pair, "1.00", "Cr"),
            ("Cash", "1.00", "Cr"),
            ("Cash", "1.00", "Dr"),
        ];
        assert!(!admitted(&multi_entry_batch("Payment", &both), &flat));
        for voucher_type in ["Journal", "Contra", "Receipt"] {
            assert!(
                !admitted(&multi_entry_batch(voucher_type, &debit), &flat),
                "{voucher_type}"
            );
        }
        // A bill-wise line.
        assert!(!admitted(&multi_entry_batch("Payment", &debit), &bill_wise));
        // A batch of which one voucher is unmeasured.
        let mut mixed = multi_entry_batch("Payment", &debit);
        mixed
            .vouchers
            .extend(multi_entry_batch("Receipt", &credit).vouchers);
        assert!(!admitted(&mixed, &flat));
        // Named only outside the vouchers, as a statement's facts can.
        let elsewhere = multi_entry_batch("Payment", &[("Cash", "1.00", "Dr")]);
        assert!(!admitted(&elsewhere, &flat));
    }
}

/// The paired identity read, then the bracketed paired catalogue read, for
/// `BRIDGE SHAPE LAB`: what validate_masters sends, and what build_import_xml
/// sends after its mode probe.
fn shape_lab_catalogue_plans(catalogue: &str) -> Vec<ScenarioPlan> {
    let company = format!("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY NAME=\"BRIDGE SHAPE LAB\"><GUID>{SHAPE_LAB_GUID}</GUID><COMPANYNUMBER>1</COMPANYNUMBER><BOOKSFROM>20260401</BOOKSFROM></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>");
    let xml = |body: &str| {
        ScenarioPlan::new(Fixture::SyntheticXml(body.to_string()))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength)
    };
    let status = || {
        ScenarioPlan::new(Fixture::ProductStatus(
            tally_protocol_simulator::ProductStatus::TallyPrime,
        ))
        .with_framing(ResponseFraming::ContentLength)
    };
    vec![
        xml(&company),
        status(),
        xml(&company),
        status(),
        xml(&company),
        xml(catalogue),
        status(),
        xml(catalogue),
        status(),
        xml(&company),
    ]
}

fn marked(value: &Value) -> Option<&str> {
    value[super::super::super::PARTY_NAME_MARKER].as_str()
}

#[tokio::test]
async fn validate_masters_offers_a_captured_crlf_spelling_for_copying() {
    let plans = shape_lab_catalogue_plans(&captured_shape_lab_catalogue());
    let simulator = SequenceSimulator::spawn(plans.clone()).expect("shape lab plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let outcome = server
        .validate_masters(&json!({"company_guid":SHAPE_LAB_GUID,
            "ledgers":["CRLF Supplier\r\n", "CRLF Supplier", "Cash"]}))
        .await
        .unwrap();
    let masters = outcome.payload["result"]["masters"].as_array().unwrap();
    assert_eq!(masters[0]["match_state"], "exact");
    assert_eq!(masters[0]["importable"], true);
    assert_eq!(
        marked(&masters[0]["exact_live_spelling"]),
        Some("CRLF Supplier\r\n")
    );
    assert!(masters[0].get("folded_twins").is_none());
    // The plain name reaches the stored one only as a near miss.
    assert_eq!(masters[1]["match_state"], "near_miss");
    assert_eq!(masters[2]["match_state"], "exact");
    assert_eq!(simulator.finish().unwrap().len(), plans.len());
}

#[tokio::test]
async fn validate_masters_marks_both_spellings_of_a_folded_twin_unimportable() {
    let plans = shape_lab_catalogue_plans(&shape_lab_catalogue_with_folded_twin());
    let simulator = SequenceSimulator::spawn(plans.clone()).expect("shape lab plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let outcome = server
        .validate_masters(&json!({"company_guid":SHAPE_LAB_GUID,
            "ledgers":["CRLF Supplier\r\n", "CRLF Supplier"]}))
        .await
        .unwrap();
    let masters = outcome.payload["result"]["masters"].as_array().unwrap();
    for master in masters {
        assert_eq!(master["match_state"], "exact", "{master}");
        assert_eq!(master["importable"], false, "{master}");
        let twins = master["folded_twins"].as_array().unwrap();
        let names = twins
            .iter()
            .filter_map(|twin| marked(&twin["name"]))
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 2, "{master}");
        assert!(names.contains(&"CRLF Supplier\r\n") && names.contains(&"CRLF Supplier"));
        assert!(twins
            .iter()
            .all(|twin| twin["parent"] == "Chemical Suppliers"));
    }
    assert_eq!(simulator.finish().unwrap().len(), plans.len());
}

/// #626: a request that names one ledger of a line-break pair by its exact
/// bytes is importable; `validate_masters_marks_both_spellings` is the same
/// pair named together.
#[tokio::test]
async fn validate_masters_admits_one_exact_ledger_of_a_line_break_pair() {
    for ledger in ["CRLF Supplier\r\n", "CRLF Supplier"] {
        let plans = shape_lab_catalogue_plans(&shape_lab_catalogue_with_folded_twin());
        let simulator = SequenceSimulator::spawn(plans).expect("shape lab plan");
        let directory = tempfile::tempdir().unwrap();
        let server = bank_server(directory.path(), simulator.address().port());
        let outcome = server
            .validate_masters(&json!({"company_guid":SHAPE_LAB_GUID,"ledgers":[ledger]}))
            .await
            .unwrap();
        let master = &outcome.payload["result"]["masters"][0];
        assert_eq!(master["importable"], true, "{master}");
        assert!(master.get("folded_twins").is_none(), "{master}");
    }
}

#[tokio::test]
async fn a_build_naming_either_spelling_of_a_folded_twin_is_refused_without_a_file() {
    // Differs by more than the line break, so no pair is admitted.
    let catalogue = captured_shape_lab_catalogue().replace("Chem Supplier 4", "crlf supplier");
    for ledger in ["CRLF Supplier\r\n", "crlf supplier"] {
        let plans = [
            mode_tests::licensed_import_probe(),
            shape_lab_catalogue_plans(&catalogue),
        ]
        .concat();
        let simulator = SequenceSimulator::spawn(plans.clone()).expect("shape lab plan");
        let directory = tempfile::tempdir().unwrap();
        let server = bank_server(directory.path(), simulator.address().port());
        let refused = server
            .build_import_xml(&json!({"company_guid":SHAPE_LAB_GUID,"vouchers":[
                {"bridge_txn_id":"txn-626","date":"2026-09-01","voucher_type":"Journal",
                 "narration":"Folded twin check","entries":[
                    {"ledger":ledger,"amount":"1.00","side":"Dr"},
                    {"ledger":"Cash","amount":"1.00","side":"Cr"}]}]}))
            .await
            .unwrap();
        let result = &refused.payload["result"];
        assert_eq!(result["state"], "refused", "{ledger:?}");
        assert_eq!(result["reason"], "ledger_has_folded_twin", "{ledger:?}");
        let twins = result["ledger_twins"].as_array().unwrap();
        assert_eq!(twins.len(), 1, "Cash has no twin");
        assert_eq!(marked(&twins[0]["requested"]), Some(ledger));
        assert_eq!(twins[0]["relation"], "fold_equal");
        assert_eq!(twins[0]["live_ledgers"].as_array().unwrap().len(), 2);
        assert!(result["next_step"].as_str().unwrap().contains("rename"));
        // Refused on the catalogue it read: nothing after it is sent, and no
        // file or journal is written.
        assert_eq!(simulator.finish().unwrap().len(), plans.len(), "{ledger:?}");
        assert!(
            !directory.path().join("imports").exists()
                || std::fs::read_dir(directory.path().join("imports"))
                    .unwrap()
                    .next()
                    .is_none(),
            "{ledger:?}"
        );
    }
}

// A refusal lists a batch's ledgers in the batch's own order and never by
// name, with or without masking. Each test below puts first the ledger that
// sorts last, reads the answer as the assistant receives it, and holds with
// the names plain and masked.

const PLAIN_AND_MASKED: [crate::agent::Redaction; 2] = [
    crate::agent::Redaction::None,
    crate::agent::Redaction::MaskParties,
];

/// `names` as a tool result carries them under `redaction`.
fn as_sent(names: &[&str], redaction: crate::agent::Redaction) -> Vec<String> {
    names
        .iter()
        .map(|name| match redaction {
            crate::agent::Redaction::MaskParties => crate::agent::mask(name),
            _ => (*name).to_string(),
        })
        .collect()
}

/// The `key` of each row of `list`, in the order sent.
fn sent_in_order(list: &Value, key: &str) -> Vec<String> {
    list.as_array()
        .expect("the refusal carries its list")
        .iter()
        .map(|row| {
            row[key]
                .as_str()
                .expect("a name is sent as text")
                .to_string()
        })
        .collect()
}

/// No list holds a ledger its batch does not name, so no tool call reaches
/// this: such a ledger goes after the named ones and never ahead of them.
#[test]
fn a_ledger_the_batch_does_not_name_is_listed_after_those_it_names() {
    // The batch names Bridge Nested Debtor WR4, Cash and WR2 Sales, in that order.
    let listed = in_batch_order(
        vec!["Not Named B", "WR2 Sales", "Not Named A", "Cash"],
        &captured_bank_payload().vouchers,
        |ledger| *ledger,
    );
    assert_eq!(listed, ["Cash", "WR2 Sales", "Not Named B", "Not Named A"]);
}

/// A build refused on the shape lab's catalogue read, as the assistant
/// receives it.
async fn shape_lab_refusal(
    catalogue: &str,
    vouchers: Value,
    redaction: crate::agent::Redaction,
) -> Value {
    let plans = [
        mode_tests::licensed_import_probe(),
        shape_lab_catalogue_plans(catalogue),
    ]
    .concat();
    let simulator = SequenceSimulator::spawn(plans.clone()).expect("shape lab plan");
    let directory = tempfile::tempdir().unwrap();
    let mut server = bank_server(directory.path(), simulator.address().port());
    server.settings.redaction = redaction;
    let response = server
        .call_tool(
            "build_import_xml",
            json!({"company_guid":SHAPE_LAB_GUID,"vouchers":vouchers}),
        )
        .await;
    assert_eq!(simulator.finish().unwrap().len(), plans.len(), "{response}");
    response["structuredContent"]["result"].clone()
}

fn one_rupee_journal(bridge_txn_id: &str, ledger: &str) -> Value {
    json!({"bridge_txn_id":bridge_txn_id,"date":"2026-09-01","voucher_type":"Journal",
        "entries":[{"ledger":ledger,"amount":"1.00","side":"Dr"},
                   {"ledger":"Cash","amount":"1.00","side":"Cr"}]})
}

#[tokio::test]
async fn the_masters_of_a_refused_build_are_listed_in_the_order_the_batch_names_them() {
    for redaction in PLAIN_AND_MASKED {
        let result = shape_lab_refusal(
            &captured_shape_lab_catalogue(),
            json!([
                one_rupee_journal("txn-a", "Chem Supplier 4"),
                one_rupee_journal("txn-b", "Absent Ledger"),
            ]),
            redaction,
        )
        .await;
        assert_eq!(result["reason"], "masters_not_exact", "{result}");
        assert_eq!(
            sent_in_order(&result["masters"], "requested"),
            as_sent(&["Chem Supplier 4", "Cash", "Absent Ledger"], redaction),
            "{result}"
        );
        // Each row moved with its name: only the last is not in the book.
        let exact = result["masters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|master| master["match_state"] == "exact")
            .collect::<Vec<_>>();
        assert_eq!(exact, [true, true, false], "{result}");
    }
}

/// #1688: a ledger whose ALIAS folds equal to a named ledger is a twin at the build, the
/// gate behind a build that names it as an exact match. The alias is added to the captured
/// catalogue's text (a state Tally's own screen refused in the cases tried), and the
/// refusal names the ledger that carries the alias. Without the aliases handed to the
/// build's twin check the same catalogue builds, so this fails if they are dropped.
#[tokio::test]
async fn an_alias_that_folds_equal_to_a_named_ledger_refuses_the_build_as_a_twin() {
    let captured = captured_shape_lab_catalogue();
    let old = "<NAME>Chem Supplier 4</NAME>";
    assert_eq!(
        captured.matches(old).count(),
        1,
        "one language list to change"
    );
    let aliased = captured.replacen(old, &format!("{old}<NAME>CASH</NAME>"), 1);
    for redaction in PLAIN_AND_MASKED {
        let result = shape_lab_refusal(
            &aliased,
            json!([one_rupee_journal("txn-a", "Chem Supplier 4")]),
            redaction,
        )
        .await;
        assert_eq!(result["reason"], "ledger_has_folded_twin", "{result}");
        assert_eq!(
            sent_in_order(&result["ledger_twins"], "requested"),
            as_sent(&["Cash"], redaction),
            "{result}"
        );
        let live = result["ledger_twins"][0]["live_ledgers"]
            .as_array()
            .unwrap();
        assert_eq!(
            live.len(),
            2,
            "the ledger and the one carrying the alias: {result}"
        );
        assert_eq!(
            live.iter()
                .filter(|ledger| ledger.get("through_alias").is_some())
                .count(),
            1,
            "{result}"
        );
    }
}

#[tokio::test]
async fn the_twins_of_a_refused_build_are_listed_in_the_order_the_batch_names_them() {
    for redaction in PLAIN_AND_MASKED {
        let result = shape_lab_refusal(
            &shape_lab_catalogue_with_folded_twin(),
            json!([
                one_rupee_journal("txn-a", "CRLF Supplier\r\n"),
                one_rupee_journal("txn-b", "CRLF Supplier"),
            ]),
            redaction,
        )
        .await;
        assert_eq!(result["reason"], "ledger_has_folded_twin", "{result}");
        assert_eq!(
            sent_in_order(&result["ledger_twins"], "requested"),
            as_sent(&["CRLF Supplier\r\n", "CRLF Supplier"], redaction),
            "{result}"
        );
    }
}

/// `body` with `ledger`'s group in a catalogue answer rewritten to Bank
/// Accounts, or unchanged when it does not hold that ledger.
fn under_bank_accounts(body: &str, ledger: &str) -> String {
    let Some(row) = body.find(&format!("<LEDGER NAME=\"{ledger}\"")) else {
        return body.to_string();
    };
    let open = "<PARENT TYPE=\"String\">";
    let from = row + body[row..].find(open).expect("a ledger row has a parent") + open.len();
    let to = from + body[from..].find("</PARENT>").expect("the parent closes");
    format!("{}Bank Accounts{}", &body[..from], &body[to..])
}

fn contra_from(bridge_txn_id: &str, ledger: &str) -> Value {
    json!({"bridge_txn_id":bridge_txn_id,"date":"2026-09-01","voucher_type":"Contra",
        "entries":[{"ledger":ledger,"amount":"12.50","side":"Dr"},
                   {"ledger":"Cash","amount":"12.50","side":"Cr"}]})
}

#[tokio::test]
async fn the_refused_cash_bank_ledgers_are_listed_in_the_order_the_batch_refuses_them() {
    for redaction in PLAIN_AND_MASKED {
        let simulator =
            SequenceSimulator::spawn(bank_build_plans()[..18].to_vec()).expect("refusal plan");
        let directory = tempfile::tempdir().unwrap();
        let mut server = bank_server(directory.path(), simulator.address().port());
        server.settings.redaction = redaction;
        let response = server
            .call_tool(
                "build_import_xml",
                json!({"company_guid":CAPTURED_GUID,"vouchers":[
                    contra_from("txn-001", "WR2 Sales"),
                    contra_from("txn-002", "Bridge Nested Debtor WR4"),
                    contra_from("txn-003", "WR2 Sales"),
                ]}),
            )
            .await;
        let result = &response["structuredContent"]["result"];
        assert_eq!(
            result["reason"], "cash_bank_ledger_not_established",
            "{response}"
        );
        assert_eq!(
            sent_in_order(&result["refused_ledgers"], "ledger"),
            as_sent(&["WR2 Sales", "Bridge Nested Debtor WR4"], redaction),
            "{response}"
        );
        // One row a ledger, however many vouchers repeat it.
        assert_eq!(
            sent_in_order(&result["refused_ledgers"], "first_bridge_txn_id"),
            ["txn-001", "txn-002"]
        );
        assert_eq!(result["refused_leg_count"], 3, "{response}");
        assert_eq!(simulator.finish().expect("requests").len(), 18);
    }
}

/// Both ledgers are moved under Bank Accounts for this test only, as in
/// `a_business_cash_answer_naming_a_bank_ledger_is_refused_at_build`.
#[tokio::test]
async fn the_refused_cash_answer_ledgers_are_listed_in_the_order_the_answers_name_them() {
    const ANSWERED: [&str; 2] = ["WR2 Sales", "Bridge Nested Debtor WR4"];
    for redaction in PLAIN_AND_MASKED {
        let plans = bank_build_plans()[..18]
            .iter()
            .cloned()
            .map(|mut plan| {
                if let Fixture::SyntheticXml(body) = &plan.fixture {
                    let moved = ANSWERED.iter().fold(body.clone(), |body, ledger| {
                        under_bank_accounts(&body, ledger)
                    });
                    plan.fixture = Fixture::SyntheticXml(moved);
                }
                plan
            })
            .collect::<Vec<_>>();
        let simulator = SequenceSimulator::spawn(plans).expect("refusal plan");
        let directory = tempfile::tempdir().unwrap();
        let mut server = bank_server(directory.path(), simulator.address().port());
        server.settings.redaction = redaction;
        let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
        let record = |row: usize, bridge_txn_id: &str, ledger: &str| {
            json!({"row": row, "disposition": {"voucher": "Contra"}, "party": "ATM CASH WITHDRAWAL",
                "ledger": ledger, "suspense": false, "bridge_txn_id": bridge_txn_id,
                "cash_movement": "withdrawal", "cash_answer": "business_cash",
                "direction": "outflow", "reversed_same_day": false})
        };
        let bytes = serde_json::to_vec_pretty(&json!({
            "schema": "bridge.bank_statement.proposals.v2",
            "proposals_id": proposals_id,
            "bank_ledger": "Cash",
            "coverage": null,
            // The vouchers come in another order than the answers, and it
            // is the answers' order the list takes.
            "vouchers": [
                contra_from("txn-002", ANSWERED[1]),
                contra_from("txn-001", ANSWERED[0]),
                contra_from("txn-003", ANSWERED[0]),
            ],
            "records": [
                record(1, "txn-001", ANSWERED[0]),
                record(2, "txn-002", ANSWERED[1]),
                record(3, "txn-003", ANSWERED[0]),
            ],
        }))
        .unwrap();
        let statements = directory.path().join("bank-statements");
        std::fs::create_dir_all(&statements).unwrap();
        std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
        let response = server
            .call_tool(
                "build_import_xml",
                json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id,
                    "proposals_sha256": sha256_hex(&bytes)}),
            )
            .await;
        let result = &response["structuredContent"]["result"];
        assert_eq!(
            result["reason"], "cash_ledger_not_cash_in_hand",
            "{response}"
        );
        assert_eq!(
            sent_in_order(&result["refused_ledgers"], "ledger"),
            as_sent(&ANSWERED, redaction),
            "{response}"
        );
        // One row a ledger, however many answers repeat it.
        assert_eq!(
            sent_in_order(&result["refused_ledgers"], "first_bridge_txn_id"),
            ["txn-001", "txn-002"]
        );
        assert_eq!(simulator.finish().expect("requests").len(), 18);
    }
}

/// A build from a proposals file counts its suspense lines by tag and never
/// lists them. Two batch-level fields are built from the vouchers and are set
/// aside by name, after they are asserted: the verification window's bounds
/// (the earliest and latest voucher dates) and the batch totals. Outside them
/// no voucher's id, date or amount appears. (An amendment's lists and some
/// refusals name vouchers by id; this build does neither.)
#[tokio::test]
async fn a_proposals_build_counts_its_suspense_lines_and_never_lists_them() {
    let tags = bridge_bank_statement::proposals::SUSPENSE_TAGS;
    let mut payload = captured_bank_payload();
    payload.vouchers[0].narration = Some(format!("ATM CASH WITHDRAWAL | ACC | {}", tags[0]));
    payload.vouchers[1].narration = Some(format!("from UNRESOLVED | ACC | {} WR2 Sales", tags[1]));
    let simulator = SequenceSimulator::spawn(bank_build_plans()).expect("proposals plan");
    let directory = tempfile::tempdir().unwrap();
    let (proposals_id, digest) = published_proposals(directory.path(), &payload);
    let response = bank_server(directory.path(), simulator.address().port())
        .call_tool_response(
            "build_import_xml",
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": digest}),
        )
        .await
        .value;
    let _ = simulator.finish();
    let mut result = response["structuredContent"]["result"].clone();
    assert_eq!(result["voucher_count"], 2, "{response}");
    assert_eq!(
        result["suspense_lines"],
        json!({"count": 2, "purpose_not_confirmed": 1, "unidentified": 1})
    );
    // The window runs from the batch's first voucher date to its last, and
    // the totals sum every voucher.
    assert_eq!(result["verification_preflight"]["from"], "20260901");
    assert_eq!(result["verification_preflight"]["to"], "20260902");
    assert_eq!(result["total_debit"], "20");
    for key in ["from", "to"] {
        result["verification_preflight"]
            .as_object_mut()
            .unwrap()
            .remove(key);
    }
    let text = result.to_string();
    for private in [
        "txn-001",
        "txn-002",
        "2026-09-01",
        "2026-09-02",
        "20260901",
        "20260902",
        "12.5",
        "7.5",
        "UNRESOLVED",
        "ATM CASH WITHDRAWAL",
        "| ACC",
    ] {
        assert!(
            !text.contains(private),
            "{private} left the machine: {text}"
        );
    }
}

// ---- the two ledgers a statement file was parsed for --------------------------

fn statement_ledgers(
    bank: &str,
    suspense: &str,
) -> super::super::super::bank_statement::StatementLedgers {
    super::super::super::bank_statement::StatementLedgers {
        bank_ledger: bank.to_string(),
        suspense_ledger: suspense.to_string(),
    }
}

fn findings_masters() -> (ObservedMasters, Vec<(String, Option<String>)>) {
    let mut ledgers = captured_demo_ledger_parents();
    ledgers.push(("Bank Suspense".into(), Some("Suspense A/c".into())));
    ledgers.push(("Parking".into(), Some("Current Assets".into())));
    ledgers.push(("Orphan".into(), Some("A Group The Book Lacks".into())));
    (observed(&ledgers, captured_demo_groups()), ledgers)
}

/// A statement belongs to a bank account: a bank ledger that reaches
/// Cash-in-Hand is refused, a real bank ledger and an unknown name are not.
/// (An unknown name is the vouchers' own admission to refuse, not this rule's.)
#[test]
fn a_statements_bank_ledger_in_cash_in_hand_is_found_and_a_bank_is_not() {
    let (masters, ledgers) = findings_masters();
    let bank_in_cash = |bank: &str| {
        statement_ledger_findings(
            &statement_ledgers(bank, "Bank Suspense"),
            &masters,
            |name| ledgers.iter().any(|(known, _)| known == name),
        )
        .bank_in_cash_in_hand
    };
    assert!(bank_in_cash("Cash"));
    assert!(!bank_in_cash("HDFC Bank Current Account"));
    assert!(!bank_in_cash("ICICI Bank CA 4471"));
    assert!(!bank_in_cash("A Ledger The Book Lacks"));
    assert!(
        !bank_in_cash("Gujarat Poly Industries"),
        "a party is not Cash-in-Hand either"
    );
}

/// Outside Suspense A/c is said only of a group that is established and is not
/// Suspense A/c; a ledger the book lacks, or one whose group does not lead to a
/// reserved group, is said to be exactly that.
#[test]
fn a_statements_suspense_ledger_is_told_apart_as_inside_outside_unestablished_or_absent() {
    let (masters, ledgers) = findings_masters();
    let warning = |suspense: &str| {
        statement_ledger_findings(
            &statement_ledgers("HDFC Bank Current Account", suspense),
            &masters,
            |name| ledgers.iter().any(|(known, _)| known == name),
        )
        .suspense
        .warning(suspense)
    };
    assert!(warning("Bank Suspense").is_empty());
    let outside = warning("Parking");
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0]["code"], "suspense_ledger_outside_suspense_group");
    assert_eq!(outside[0]["reserved_group"], "Current Assets");
    let party = warning("Gujarat Poly Industries");
    assert_eq!(party[0]["code"], "suspense_ledger_outside_suspense_group");
    assert_eq!(party[0]["reserved_group"], "Sundry Creditors");
    let unestablished = warning("Orphan");
    assert_eq!(
        unestablished[0]["code"],
        "suspense_ledger_group_not_established"
    );
    assert_eq!(unestablished[0]["reserved_group"], Value::Null);
    let absent = warning("A Ledger The Book Lacks");
    assert_eq!(absent[0]["code"], "suspense_ledger_not_in_book");
}

/// Publish `vouchers` as a proposals file for a parse of `bank_ledger` with
/// `suspense_ledger`, returning build_import_xml's arguments.
fn statement_proposals(
    directory: &std::path::Path,
    vouchers: Value,
    bank_ledger: &str,
    suspense_ledger: &str,
) -> Value {
    let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
    let document = json!({
        "schema": "bridge.bank_statement.proposals.v1",
        "proposals_id": proposals_id,
        "bank_ledger": bank_ledger,
        "suspense_ledger": suspense_ledger,
        "vouchers": vouchers,
        "records": [],
    });
    let bytes = serde_json::to_vec_pretty(&document).unwrap();
    let statements = directory.join("bank-statements");
    std::fs::create_dir_all(&statements).unwrap();
    std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
    json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)})
}

/// The build plans with the captured catalogue and group reads rewritten in
/// memory, so one ledger sits under another group. This exercises Bridge's own
/// rule and is no evidence of what Tally does.
fn bank_plans_moving(ledger: &str, from: &str, to: &str, take: Option<usize>) -> Vec<ScenarioPlan> {
    let plans = bank_build_plans();
    let plans = &plans[..take.unwrap_or(plans.len())];
    plans
        .iter()
        .cloned()
        .map(|mut plan| {
            if let Fixture::SyntheticXml(body) = &plan.fixture {
                if body.contains(&format!("<LEDGER NAME=\"{ledger}\"")) {
                    let moved = body.replace(
                        &format!("<PARENT TYPE=\"String\">{from}</PARENT>"),
                        &format!("<PARENT TYPE=\"String\">{to}</PARENT>"),
                    );
                    assert_ne!(&moved, body, "the rewrite must apply");
                    plan.fixture = Fixture::SyntheticXml(moved);
                }
            }
            plan
        })
        .collect()
}

#[tokio::test]
async fn a_statement_whose_bank_ledger_is_cash_in_hand_is_refused_before_any_file_is_written() {
    // Cash is the captured book's own Cash-in-Hand ledger.
    let simulator = SequenceSimulator::spawn(bank_build_plans()[..18].to_vec()).expect("plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let vouchers = serde_json::to_value(captured_bank_payload().vouchers).unwrap();
    let args = statement_proposals(directory.path(), vouchers, "Cash", "Suspense");
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "statement_bank_ledger_not_a_bank");
    let refused = result["refused_ledgers"].as_array().unwrap();
    assert_eq!(refused.len(), 1);
    assert_eq!(result["refused_ledgers_omitted"], 0);
    assert_eq!(refused[0]["requires"], "bank");
    assert_eq!(refused[0]["state"], "cash_bank");
    assert_eq!(refused[0]["reserved_group"], "Cash-in-Hand");
    assert!(!directory.path().join("imports").exists());
    assert_eq!(simulator.finish().expect("requests").len(), 18);
}

/// The same file, with the book's Cash ledger moved under Bank Accounts for
/// this test only, builds: the refusal is the group, not the name. Its suspense
/// ledger is outside Suspense A/c, so the build warns and still writes.
#[tokio::test]
async fn a_statement_whose_suspense_ledger_is_outside_suspense_a_c_builds_with_a_warning() {
    let codes_of = |response: &Value| {
        response["structuredContent"]["result"]["statement_ledger_warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|warning| warning["code"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let vouchers = serde_json::to_value(captured_bank_payload().vouchers).unwrap();
    // Cash under Bank Accounts; "WR2 Sales" (the suspense ledger named here) stays under Sales Accounts.
    let simulator = SequenceSimulator::spawn(bank_plans_moving(
        "Cash",
        "Cash-in-Hand",
        "Bank Accounts",
        None,
    ))
    .expect("plan");
    let directory = tempfile::tempdir().unwrap();
    let args = statement_proposals(directory.path(), vouchers.clone(), "Cash", "WR2 Sales");
    let response = bank_server(directory.path(), simulator.address().port())
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 2, "{response}");
    assert_eq!(
        codes_of(&response),
        ["suspense_ledger_outside_suspense_group"],
        "{response}"
    );
    assert_eq!(
        response["structuredContent"]["result"]["statement_ledger_warnings"][0]["reserved_group"],
        "Sales Accounts"
    );
    assert!(directory
        .path()
        .join("imports")
        .join(format!("{}.xml", result["batch_id"].as_str().unwrap()))
        .exists());
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );

    // The suspense ledger under Suspense A/c: the same build, no such warning.
    let simulator = SequenceSimulator::spawn({
        let mut plans = bank_plans_moving("Cash", "Cash-in-Hand", "Bank Accounts", None);
        plans = plans
            .into_iter()
            .map(|mut plan| {
                if let Fixture::SyntheticXml(body) = &plan.fixture {
                    if body.contains("<LEDGER NAME=\"WR2 Sales\"") {
                        plan.fixture = Fixture::SyntheticXml(body.replace(
                            "<PARENT TYPE=\"String\">Sales Accounts</PARENT>",
                            "<PARENT TYPE=\"String\">Suspense A/c</PARENT>",
                        ));
                    }
                }
                plan
            })
            .collect();
        plans
    })
    .expect("plan");
    let directory = tempfile::tempdir().unwrap();
    let args = statement_proposals(directory.path(), vouchers, "Cash", "WR2 Sales");
    let response = bank_server(directory.path(), simulator.address().port())
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    assert_eq!(
        response["structuredContent"]["result"]["voucher_count"], 2,
        "{response}"
    );
    assert!(codes_of(&response).is_empty(), "{response}");
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );
}

// ---- statement facts written at build (#1392) -------------------------------------

/// A version 2 proposals file for a parse of `bank_ledger`, returning
/// build_import_xml's arguments.
pub(super) fn statement_v2(
    directory: &std::path::Path,
    bank_ledger: &str,
    coverage: Value,
    vouchers: Value,
    records: Value,
) -> Value {
    let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
    let document = json!({
        "schema": "bridge.bank_statement.proposals.v2",
        "proposals_id": proposals_id,
        "bank_ledger": bank_ledger,
        "coverage": coverage,
        "vouchers": vouchers,
        "records": records,
    });
    let bytes = serde_json::to_vec_pretty(&document).unwrap();
    let statements = directory.join("bank-statements");
    std::fs::create_dir_all(&statements).unwrap();
    std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
    json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)})
}

fn contra_row() -> &'static str {
    static TEXT: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| format!("st-20260901-{}a1", padn(0, 14)));

    &TEXT
}
fn skip_row() -> &'static str {
    static TEXT: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| format!("st-20260902-{}a2", padn(0, 14)));
    &TEXT
}
fn outflow_skip_row() -> &'static str {
    static TEXT: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| format!("st-20260903-{}a3", padn(0, 14)));
    &TEXT
}
/// The captured plans with both money-bearing demo ledgers moved under Bank
/// Accounts, for this test only, so a Contra between them is admitted.
pub(super) fn two_bank_plans() -> Vec<ScenarioPlan> {
    bank_build_plans()
        .into_iter()
        .map(|mut plan| {
            if let Fixture::SyntheticXml(body) = &plan.fixture {
                let moved = ["WR2 Sales", "Bridge Nested Debtor WR4"]
                    .iter()
                    .fold(body.clone(), |body, ledger| {
                        under_bank_accounts(&body, ledger)
                    });
                plan.fixture = Fixture::SyntheticXml(moved);
            }
            plan
        })
        .collect()
}

/// A record the parse writes for a Contra or a skipped row.
pub(super) fn record(
    txn: &str,
    disposition: Value,
    ledger: &str,
    direction: &str,
    reversed: bool,
) -> Value {
    json!({"row": 1, "date": "2026-09-01", "disposition": disposition, "amount": "12.50",
        "party": "SYNTHETIC", "ledger": ledger, "suspense": false, "bridge_txn_id": txn,
        "reference": &p6(1, 12), "instrument": "000417",
        "direction": direction, "reversed_same_day": reversed})
}

fn statement_contra() -> Value {
    json!({"bridge_txn_id": contra_row(), "date": "2026-09-01", "voucher_type": "Contra",
        "entries": [{"ledger": "Bridge Nested Debtor WR4", "amount": "12.50", "side": "Dr"},
                    {"ledger": "WR2 Sales", "amount": "12.50", "side": "Cr"}]})
}

fn contra_record() -> Value {
    let mut contra = record(
        contra_row(),
        json!({"voucher": "Contra"}),
        "Bridge Nested Debtor WR4",
        "outflow",
        true,
    );
    contra["date"] = json!("2026-09-01");
    contra
}

fn skip_record_of(ledger: &str) -> Value {
    let mut skip = record(skip_row(), json!("skipped"), ledger, "inflow", true);
    skip["date"] = json!("2026-09-02");
    skip["amount"] = json!("7.50");
    skip["reference"] = json!(&p6(2, 12));
    skip["instrument"] = Value::Null;
    skip
}

/// A skipped row of the opposite direction, with no reversal.
fn outflow_skip_record() -> Value {
    let mut skip = skip_record_of("Cash");
    skip["bridge_txn_id"] = json!(outflow_skip_row());
    skip["direction"] = json!("outflow");
    skip["reversed_same_day"] = json!(false);
    skip["date"] = json!("2026-09-03");
    skip["reference"] = Value::Null;
    skip
}

fn guid_of(batch: &ImportLedgerLine, name: &str) -> String {
    batch
        .binding
        .ledgers()
        .into_iter()
        .flatten()
        .find(|bound| bound.name == name)
        .unwrap_or_else(|| panic!("{name} is not bound"))
        .guid
        .clone()
}

fn no_skip_file() -> std::io::BufReader<std::io::Empty> {
    std::io::BufReader::new(std::io::empty())
}

/// A Contra and a skipped row from a version 2 file are written as the batch's
/// facts, with the ledgers they name bound by the same catalogue read, and the
/// view's fact builder reads them back from the journal.
#[tokio::test]
async fn a_version_two_statement_build_writes_facts_the_transfer_view_reads() {
    let simulator = SequenceSimulator::spawn(two_bank_plans()).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let args = statement_v2(
        directory.path(),
        "WR2 Sales",
        json!({"from": "2026-08-02", "to": "2026-09-29"}),
        json!([statement_contra()]),
        json!([
            contra_record(),
            skip_record_of("Cash"),
            outflow_skip_record()
        ]),
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 1, "{response}");
    assert_eq!(
        simulator.finish().expect("requests").len(),
        44 + BUILD_NUMBERING_PLANS
    );

    let batch_id = result["batch_id"].as_str().unwrap();
    let saved = server
        .latest_import_snapshot(batch_id)
        .unwrap()
        .unwrap()
        .batch;
    let wr2 = guid_of(&saved, "WR2 Sales");
    let cash = guid_of(&saved, "Cash");
    let facts: Value = serde_json::to_value(saved.statement.as_ref().expect("facts")).unwrap();
    assert_eq!(
        facts,
        json!({
            "bank_ledger_guid": wr2,
            "coverage": {"from": "20260802", "to": "20260929"},
            "contra_rows": [{"bridge_txn_id": contra_row(), "reference": &p6(1, 12),
                "instrument": "000417", "reversed_same_day": true}],
            "skip_rows": [{"bridge_txn_id": skip_row(), "date": "20260902", "amount": "7.50",
                "direction": "inflow", "other_ledger_guid": cash, "reference": &p6(2, 12),
                "reversed_same_day": true},
                {"bridge_txn_id": outflow_skip_row(), "date": "20260903", "amount": "7.50",
                "direction": "outflow", "other_ledger_guid": cash}],
        })
    );

    // the fact builder reads the same journal: the skip and the Contra, each
    // with the flag it was written with
    let journal = server
        .import_journal_while_admitted()
        .unwrap()
        .expect("a journal");
    let found = ledger::transfer_facts(journal, no_skip_file(), CAPTURED_GUID, None, None).unwrap();
    let [skip, outflow] = &found.skips[..] else {
        panic!("two skips: {found:?}");
    };
    assert_eq!(
        skip.key.row,
        crate::agent::transfer_pairing::StatementRowId::new(skip_row())
    );
    assert!(skip.reversed_same_day);
    assert_eq!(
        outflow.direction,
        crate::agent::transfer_pairing::Direction::Outflow
    );
    assert_eq!(
        skip.direction,
        crate::agent::transfer_pairing::Direction::Inflow
    );
    assert!(!outflow.reversed_same_day);
    let [contra] = &found.contras[..] else {
        panic!("one Contra: {found:?}");
    };
    assert!(contra.reversed_same_day);
}

/// A skipped row's instrument, the cheque or number its statement prints, is
/// written into the batch's facts as it is for a Contra row.
#[tokio::test]
async fn a_skipped_rows_instrument_is_written_into_the_facts() {
    let simulator = SequenceSimulator::spawn(two_bank_plans()).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let mut skip = skip_record_of("Cash");
    skip["instrument"] = json!("000418");
    let args = statement_v2(
        directory.path(),
        "WR2 Sales",
        json!({"from": "2026-08-02", "to": "2026-09-29"}),
        json!([statement_contra()]),
        json!([contra_record(), skip, outflow_skip_record()]),
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 1, "{response}");
    simulator.finish().expect("requests");
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    let facts = saved.statement.as_ref().expect("facts");
    assert_eq!(facts["skip_rows"][0]["instrument"], "000418", "{facts}");
    assert!(facts["skip_rows"][1].get("instrument").is_none(), "{facts}");
}

/// The statement's bank ledger and a skipped row's other ledger are held to the
/// catalogue like a voucher's: one the book does not hold is refused as the
/// masters are, and nothing is written.
#[tokio::test]
async fn a_skips_other_ledger_missing_from_the_book_refuses_the_build() {
    let plans = bank_build_plans()[..12].to_vec();
    let simulator = SequenceSimulator::spawn(plans).expect("plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let args = statement_v2(
        directory.path(),
        "Cash",
        Value::Null,
        serde_json::to_value(captured_bank_payload().vouchers).unwrap(),
        json!([skip_record_of("Ghost Bank")]),
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "masters_not_exact", "{response}");
    let missing: Vec<_> = result["masters"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|master| master["match_state"] != "exact")
        .collect();
    assert_eq!(missing.len(), 1, "{response}");
    assert_eq!(missing[0]["match_state"], "missing");
    assert!(!directory.path().join("imports").exists());
    assert_eq!(simulator.finish().expect("requests").len(), 12);
}

/// Facts that disagree with the batch's own vouchers are never written: here a
/// Contra voucher the file's records do not name. The check runs under the
/// admission lock, before the book's mark and the preflight are read.
#[tokio::test]
async fn facts_that_disagree_with_their_vouchers_are_refused_and_nothing_is_written() {
    let simulator = SequenceSimulator::spawn(two_bank_plans()[..18].to_vec()).expect("build plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let args = statement_v2(
        directory.path(),
        "WR2 Sales",
        Value::Null,
        json!([statement_contra()]),
        json!([skip_record_of("Cash")]),
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "statement_facts_invalid", "{response}");
    assert_eq!(result["check"], "contra_voucher_not_in_facts");
    assert_eq!(simulator.finish().expect("requests").len(), 18);
    let imports = directory.path().join("imports");
    assert!(!imports.exists() || std::fs::read_dir(imports).unwrap().next().is_none());
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
}

/// A file written before facts existed builds as it did, with none; but it
/// cannot say which Contras it holds or which rows it skipped, so one that
/// holds either is refused before any read.
#[tokio::test]
async fn a_version_one_file_holding_a_skip_or_a_contra_is_refused_as_legacy() {
    let directory = tempfile::tempdir().unwrap();
    // port 9: any Tally read would fail differently from the refusal below
    let server = bank_server(directory.path(), 9);
    let publish = |vouchers: Value, records: Value| {
        let proposals_id = format!("statement-{}", uuid::Uuid::new_v4());
        let bytes = serde_json::to_vec_pretty(&json!({
            "schema": "bridge.bank_statement.proposals.v1",
            "proposals_id": proposals_id,
            "vouchers": vouchers,
            "records": records,
        }))
        .unwrap();
        let statements = directory.path().join("bank-statements");
        std::fs::create_dir_all(&statements).unwrap();
        std::fs::write(statements.join(format!("{proposals_id}.json")), &bytes).unwrap();
        json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": sha256_hex(&bytes)})
    };
    let payments = serde_json::to_value(captured_bank_payload().vouchers).unwrap();
    for (vouchers, records) in [
        (
            payments.clone(),
            json!([{"disposition": "skipped", "bridge_txn_id": skip_row()}]),
        ),
        (json!([statement_contra()]), json!([])),
    ] {
        let response = server
            .call_tool_response("build_import_xml", publish(vouchers, records))
            .await
            .value;
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"], "proposals_legacy",
            "{response}"
        );
    }
}

/// A version 1 file of Payments and Receipts, like an inline batch, records no
/// facts.
#[tokio::test]
async fn a_version_one_payment_file_and_an_inline_batch_write_no_facts() {
    let payload = captured_bank_payload();
    let simulator = SequenceSimulator::spawn(bank_build_plans()).expect("proposals plan");
    let directory = tempfile::tempdir().unwrap();
    let (proposals_id, digest) = published_proposals(directory.path(), &payload);
    let server = bank_server(directory.path(), simulator.address().port());
    let response = server
        .call_tool_response(
            "build_import_xml",
            json!({"company_guid": CAPTURED_GUID, "proposals_id": proposals_id, "proposals_sha256": digest}),
        )
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 2, "{response}");
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    assert!(saved.statement.is_none());

    let simulator = SequenceSimulator::spawn(bank_build_plans()).expect("inline plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let response = server
        .call_tool_response("build_import_xml", serde_json::to_value(&payload).unwrap())
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["voucher_count"], 2, "{response}");
    let saved = server
        .latest_import_snapshot(result["batch_id"].as_str().unwrap())
        .unwrap()
        .unwrap()
        .batch;
    assert!(saved.statement.is_none());
}

/// The requests a skip-only build makes: the company identity, then the
/// bracketed catalogue read, and no mode probe, group read or preflight.
pub(super) fn skip_only_plans() -> Vec<ScenarioPlan> {
    import_family_cycle_plans()[..10].to_vec()
}

/// A statement of which every row was skipped has no batch: its skipped rows
/// are recorded in a file of their own, and nothing is built, journaled or sent.
#[tokio::test]
async fn a_statement_of_only_skipped_rows_is_recorded_and_builds_nothing() {
    let simulator = SequenceSimulator::spawn(skip_only_plans()).expect("skip-only plan");
    let port = simulator.address().port();
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), port);
    let args = statement_v2(
        directory.path(),
        "WR2 Sales",
        json!({"from": "2026-08-02", "to": "2026-09-29"}),
        json!([]),
        json!([skip_record_of("Cash")]),
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "skips_recorded", "{response}");
    assert_eq!(result["skipped_rows"], 1);
    let record_id = result["record_id"].as_str().unwrap();
    assert_eq!(simulator.finish().expect("requests").len(), 10);

    // one record in the skip file, none in the journal, no file for Tally
    let text = std::fs::read_to_string(directory.path().join("agent-import-statement-skips.jsonl"))
        .unwrap();
    let records =
        statement_facts::read_skip_records(std::io::BufReader::new(text.as_bytes())).unwrap();
    let [record] = &records[..] else {
        panic!("one record: {text}");
    };
    assert_eq!(record.record_id, record_id);
    assert!(record_id.starts_with("skips-"));
    assert_eq!(record.company_guid, CAPTURED_GUID);
    assert_eq!(record.endpoint_origin, format!("http://127.0.0.1:{port}"));
    assert!(record.built_at.ends_with('Z'));
    assert!(record.statement.contra_rows.is_empty());
    assert_eq!(record.statement.skip_rows.len(), 1);
    assert_eq!(record.statement.skip_rows[0].bridge_txn_id, skip_row());
    assert!(!record.statement.skip_rows[0].other_ledger_guid.is_empty());
    assert_ne!(
        record.statement.skip_rows[0].other_ledger_guid,
        record.statement.bank_ledger_guid
    );
    assert!(statement_facts::validate_skip_record(record).is_ok());
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
    let imports = directory.path().join("imports");
    assert!(!imports.exists() || std::fs::read_dir(imports).unwrap().next().is_none());

    // the fact builder reads it back
    let found = ledger::transfer_facts(
        no_skip_file(),
        std::io::BufReader::new(text.as_bytes()),
        CAPTURED_GUID,
        None,
        None,
    )
    .unwrap();
    assert_eq!(found.skips.len(), 1);
}

/// The two ledgers of a skip-only statement are held to the book like any
/// voucher ledger, and a refusal records nothing.
#[tokio::test]
async fn a_skip_only_statement_naming_a_ledger_the_book_lacks_records_nothing() {
    let simulator = SequenceSimulator::spawn(skip_only_plans()).expect("skip-only plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let args = statement_v2(
        directory.path(),
        "WR2 Sales",
        Value::Null,
        json!([]),
        json!([skip_record_of("Ghost Bank")]),
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "masters_not_exact", "{response}");
    assert!(!directory
        .path()
        .join("agent-import-statement-skips.jsonl")
        .exists());
    assert_eq!(simulator.finish().expect("requests").len(), 10);
}

/// Whatever the caller's spelling of the company's GUID, a skip-only record
/// holds the canonical form the journal's records hold.
#[tokio::test]
async fn a_skip_only_record_holds_the_canonical_company_guid() {
    let simulator = SequenceSimulator::spawn(skip_only_plans()).expect("skip-only plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let mut args = statement_v2(
        directory.path(),
        "WR2 Sales",
        Value::Null,
        json!([]),
        json!([skip_record_of("Cash")]),
    );
    args["company_guid"] = json!(CAPTURED_GUID.to_uppercase());
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    assert_eq!(
        response["structuredContent"]["result"]["state"], "skips_recorded",
        "{response}"
    );
    let text = std::fs::read_to_string(directory.path().join("agent-import-statement-skips.jsonl"))
        .unwrap();
    let records =
        statement_facts::read_skip_records(std::io::BufReader::new(text.as_bytes())).unwrap();
    assert_eq!(records[0].company_guid, CAPTURED_GUID);
    assert_ne!(CAPTURED_GUID, CAPTURED_GUID.to_uppercase());
}

/// A skip-only record is held to the checks the view makes when it reads it:
/// a row skipped to the statement's own bank ledger is refused, and nothing is
/// recorded.
#[tokio::test]
async fn a_skip_only_record_failing_a_check_is_refused_and_not_recorded() {
    let simulator = SequenceSimulator::spawn(skip_only_plans()).expect("skip-only plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let args = statement_v2(
        directory.path(),
        "WR2 Sales",
        Value::Null,
        json!([]),
        json!([skip_record_of("WR2 Sales")]),
    );
    let response = server
        .call_tool_response("build_import_xml", args)
        .await
        .value;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "statement_facts_invalid", "{response}");
    assert_eq!(result["check"], "skip_ledgers_equal");
    assert!(!directory
        .path()
        .join("agent-import-statement-skips.jsonl")
        .exists());
    assert_eq!(simulator.finish().expect("requests").len(), 10);
}

/// The record is appended under the exclusive admission lock: while another
/// holder has it, nothing is recorded. A skip-only statement takes neither an
/// amendment nor an approval, which mean nothing without a batch.
#[tokio::test]
async fn a_skip_only_statement_waits_for_the_admission_lock_and_takes_no_amendment() {
    let simulator = SequenceSimulator::spawn(skip_only_plans()).expect("skip-only plan");
    let directory = tempfile::tempdir().unwrap();
    let server = bank_server(directory.path(), simulator.address().port());
    let args = statement_v2(
        directory.path(),
        "WR2 Sales",
        Value::Null,
        json!([]),
        json!([skip_record_of("Cash")]),
    );
    let held = server.lock_import_admission().unwrap();
    let response = server
        .call_tool_response("build_import_xml", args.clone())
        .await
        .value;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_admission_busy",
        "{response}"
    );
    drop(held);
    assert_eq!(simulator.finish().expect("requests").len(), 10);
    assert!(!directory
        .path()
        .join("agent-import-statement-skips.jsonl")
        .exists());

    // refused before any read
    let no_reads = bank_server(directory.path(), 9);
    for (key, value, code) in [
        (
            "amends_batch_id",
            json!(format!(
                "bridge-{}",
                uuid::Uuid::from_u128((0x4000u128 << 64) | (0x8000u128 << 48) | 1)
            )),
            "skip_only_statement_cannot_amend",
        ),
        (
            "on_account_approvals",
            json!([{"party_digest": "a".repeat(64)}]),
            "skip_only_statement_takes_no_approvals",
        ),
    ] {
        let mut extra = args.clone();
        extra[key] = value;
        let response = no_reads
            .call_tool_response("build_import_xml", extra)
            .await
            .value;
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"], code,
            "{response}"
        );
    }
}

// The tests below hold what the mutation record for `agent_import_cash_bank.rs`
// found no test holding (#2058).

/// Each gap in a ledger's ancestry gives its own reason, so the refusal says
/// which fact is missing and not only that one is.
#[test]
fn each_gap_in_a_ledgers_ancestry_gives_its_own_reason() {
    let groups = captured_groups();
    let root = groups
        .iter()
        .find(|group| group.name == "Capital Account")
        .and_then(|group| group.parent.nonempty_returned_text().map(str::to_string))
        .expect("a captured top-level group names the reserved root");
    let mut repeated = groups.clone();
    repeated.push(TallyNamedMaster {
        name: "Bank Accounts".into(),
        parent: PartyLedgerMasterFieldObservation::Returned("Current Assets".into()),
        reserved_name: Some("Bank Accounts".into()),
    });
    let mut unattributed = groups.clone();
    for row in &mut unattributed {
        row.reserved_name = None;
    }
    let mut looping = groups.clone();
    looping.push(TallyNamedMaster {
        name: "Looping Group".into(),
        parent: PartyLedgerMasterFieldObservation::Returned("Looping Group".into()),
        reserved_name: Some(String::new()),
    });
    for (ledgers, rows, reason) in [
        (
            vec![("Probe Ledger".to_string(), None)],
            groups.clone(),
            "Tally returned no parent group for this ledger.",
        ),
        (
            under(&root),
            groups.clone(),
            "The ledger's group ancestry reaches the account root without a predefined group identity.",
        ),
        (
            under("Imported Bank Group"),
            groups.clone(),
            "A group in the ledger's ancestry is absent from the observed group collection.",
        ),
        (
            under("Bank Accounts"),
            repeated,
            "The observed group collection repeated a group name in this ancestry.",
        ),
        (
            under("Bank Accounts"),
            unattributed,
            "A group in the ledger's ancestry omitted RESERVEDNAME, so its identity survives no rename.",
        ),
        (
            under("Looping Group"),
            looping,
            "The observed group ancestry contains a cycle.",
        ),
        (
            Vec::new(),
            groups.clone(),
            "The observed ledger catalogue does not carry this ledger.",
        ),
    ] {
        assert_eq!(
            observed(&ledgers, rows).classify("Probe Ledger"),
            CashBankState::NotEstablished { reason }
        );
    }
}

/// The demo company's captured groups, with a `Bank OCC A/c` group added by
/// hand and three invented ledgers: one under a bank group, one under a money
/// group Bridge does not admit, and one under a party group, for the detail and
/// refusal tests below.
fn detail_probes() -> ObservedMasters {
    let mut groups = captured_demo_groups();
    groups.push(TallyNamedMaster {
        name: "Bank OCC A/c".into(),
        parent: PartyLedgerMasterFieldObservation::Returned("Loans (Liability)".into()),
        reserved_name: Some("Bank OCC A/c".into()),
    });
    let ledgers = [
        ("Bank Probe", "Bank Accounts"),
        ("Credit Probe", "Bank OCC A/c"),
        ("Party Probe", "Sundry Debtors"),
    ]
    .map(|(ledger, group)| (ledger.to_string(), Some(group.to_string())));
    observed(&ledgers, groups)
}

/// Each state's detail names the reserved group the walk reached, and an
/// unadmitted money group's detail also names the evidence it lacks and that
/// neither side of a voucher admits it.
#[test]
fn each_state_names_its_reserved_group_in_its_detail() {
    let masters = detail_probes();
    assert_eq!(
        masters.classify("Bank Probe").detail(),
        "The ledger's group ancestry reaches the reserved Bank Accounts identity."
    );
    let credit = masters.classify("Credit Probe");
    assert_eq!(
        credit.detail(),
        "The ledger's group ancestry reaches the reserved Bank OCC A/c identity, which holds money — but that identity has never appeared in a captured group set. ComplyEaze Bridge admits it on neither side of a voucher."
    );
    assert_eq!(credit.reserved_group(), Some("Bank OCC A/c"));
    assert_eq!(
        masters.classify("Party Probe").detail(),
        "The ledger's group ancestry reaches the reserved Sundry Debtors identity, which holds no cash or bank balance."
    );
}

/// An admitted leg has no refusal, and a refused counterparty's refusal is the
/// ledger's detail followed by advice naming the voucher type.
#[test]
fn a_counterparty_refusal_carries_the_detail_and_names_the_voucher_type() {
    let masters = detail_probes();
    let bank = masters.classify("Bank Probe");
    assert_eq!(LegRequirement::Money.refusal(&bank, "Receipt"), None);
    assert_eq!(
        LegRequirement::Counterparty.refusal(&masters.classify("Party Probe"), "Receipt"),
        None
    );
    assert_eq!(
        LegRequirement::Counterparty.refusal(&bank, "Receipt"),
        Some(format!(
            "{} Money on both sides of a Receipt is a Contra; book it as one.",
            bank.detail()
        ))
    );
    let unknown =
        observed(&under("Imported Bank Group"), captured_groups()).classify("Probe Ledger");
    assert_eq!(
        LegRequirement::Counterparty.refusal(&unknown, "Receipt"),
        Some(format!(
            "{} A Receipt counterparty must be established as holding no money, and this one could not be classified either way.",
            unknown.detail()
        ))
    );
}

/// A reserved identity is matched whatever its case and surrounding spaces,
/// as the two tables say they compare. Every captured `RESERVEDNAME` is in
/// the tables' own spelling, so the other spellings here are synthetic.
#[test]
fn a_reserved_identity_matches_whatever_its_case_and_padding() {
    let respelled = |identity: &str, spelling: &str| {
        let mut groups = captured_demo_groups();
        let group = groups
            .iter_mut()
            .find(|group| group.reserved_name.as_deref() == Some(identity))
            .expect("a captured group carries the identity");
        group.reserved_name = Some(spelling.to_string());
        let name = group.name.clone();
        observed(&under(&name), groups).classify("Probe Ledger")
    };
    for spelling in ["bank accounts", " Bank Accounts "] {
        assert_eq!(
            respelled("Bank Accounts", spelling),
            CashBankState::Established {
                reserved_group: "Bank Accounts"
            },
            "{spelling:?}"
        );
    }
    for spelling in ["sundry debtors", " Sundry Debtors "] {
        assert_eq!(
            respelled("Sundry Debtors", spelling),
            CashBankState::OtherReservedGroup {
                reserved_group: spelling.into()
            },
            "{spelling:?}"
        );
    }
    for spelling in ["suspense a/c", " Suspense A/c "] {
        assert!(
            respelled("Suspense A/c", spelling).is_suspense(),
            "{spelling:?}"
        );
    }
}

#[track_caller]
fn assert_unknown_reserved_identity(identity: &str) {
    let mut groups = captured_demo_groups();
    groups.push(TallyNamedMaster {
        name: "Near Miss Probe Group".into(),
        parent: PartyLedgerMasterFieldObservation::Returned("Current Liabilities".into()),
        reserved_name: Some(identity.into()),
    });
    let mut ledgers = captured_demo_ledger_parents();
    ledgers.push((
        "Near Miss Probe Ledger".into(),
        Some("Near Miss Probe Group".into()),
    ));
    let state = observed(&ledgers, groups).classify("Near Miss Probe Ledger");
    assert_eq!(
        state,
        CashBankState::NotEstablished {
            reason: "The group's reserved identity is one no captured response exhibits, so it establishes neither that the ledger holds money nor that it does not."
        },
        "{identity:?}"
    );
    assert!(
        !LegRequirement::Money.admits(&state),
        "{identity:?} must not be admitted as money"
    );
    assert!(
        !LegRequirement::Counterparty.admits(&state),
        "{identity:?} must not be admitted as a counterparty"
    );
}

/// Prefixes, suffixes, inner parts of money identities and identities that
/// carry one with text before it, after it or on both sides remain unknown:
/// only an exact normalized table entry establishes money.
#[test]
fn money_reserved_identities_do_not_match_by_partial_overlap() {
    for identity in [
        "Bank",
        "OD A/c",
        "Bank Accounts Escrow",
        "Escrow Bank Accounts",
        "ank Account",
        "Escrow Bank Accounts Holdback",
    ] {
        assert_unknown_reserved_identity(identity);
    }
}

/// The non-money table is exact for the same six overlap shapes; a partial
/// match must not turn an unknown identity into an admitted counterparty.
#[test]
fn non_money_reserved_identities_do_not_match_by_partial_overlap() {
    for identity in [
        "Sundry",
        "Debtors",
        "Sundry Debtors Escrow",
        "Escrow Sundry Debtors",
        "undry Debtor",
        "Escrow Sundry Debtors Holdback",
    ] {
        assert_unknown_reserved_identity(identity);
    }
}

/// ASCII case folding deliberately leaves Kelvin sign unchanged, although
/// Unicode lower-casing would make this spelling equal to Bank Accounts.
#[test]
fn unicode_case_folding_does_not_establish_a_money_reserved_identity() {
    let identity = "Ban\u{212A} Accounts";
    assert_eq!(identity.to_lowercase(), "bank accounts");
    assert_unknown_reserved_identity(identity);
}

/// The production table classifies every captured predefined identity: three
/// as money Bridge admits and the other 25 as not a money group. None is left
/// unknown.
#[test]
fn every_captured_predefined_identity_is_classified() {
    let groups = captured_demo_groups();
    let mut money = Vec::new();
    let mut other = 0;
    for group in groups.iter().filter(|group| {
        group
            .reserved_name
            .as_deref()
            .is_some_and(|name| !name.is_empty())
    }) {
        match observed(&under(&group.name), groups.clone()).classify("Probe Ledger") {
            CashBankState::Established { reserved_group } => money.push(reserved_group),
            CashBankState::OtherReservedGroup { .. } => other += 1,
            state => panic!("{}: {state:?}", group.name),
        }
    }
    money.sort_unstable();
    assert_eq!(money, ["Bank Accounts", "Bank OD A/c", "Cash-in-Hand"]);
    assert_eq!(other, 25);
}

/// A ledger is found by its exact catalogue spelling, spaces included.
#[test]
fn a_ledger_is_found_by_its_exact_catalogue_spelling() {
    let ledgers = vec![
        ("Cash ".to_string(), Some("Cash-in-Hand".to_string())),
        (" Cash".to_string(), Some("Cash-in-Hand".to_string())),
    ];
    let masters = observed(&ledgers, captured_demo_groups());
    assert_eq!(
        masters.classify("Cash "),
        CashBankState::Established {
            reserved_group: "Cash-in-Hand"
        }
    );
    assert_eq!(
        masters.classify(" Cash"),
        CashBankState::Established {
            reserved_group: "Cash-in-Hand"
        }
    );
    assert_eq!(masters.classify("Cash").state(), "not_established");
}
