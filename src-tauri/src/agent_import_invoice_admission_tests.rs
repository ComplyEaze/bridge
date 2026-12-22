//! One Sales invoice admission, and one read-back, run from the first request
//! to the last against the scripted transport, on one book's answers only:
//! BRIDGE PILOT LAB (the `pilot-lab` set; its PROVENANCE table is beside the
//! fixtures). Every answer is Tally's own bytes, from three days of the book
//! (the 9 Oct set, the company object `O` of 12 Oct and the ledger catalogue of
//! 21 Oct), except the rates read `Q`, which is DERIVED: the lab's 21 Oct answer
//! to the read restricted to the invoice ledgers' parents, cut to the invoice's
//! ledgers (below). The read-back `R` is also DERIVED: its registration name and
//! GSTIN are inserted by `with_registration` and are not part of the capture.
//!
//! - The admission: the company list, the marks, the book extent, the
//!   currencies, the ledger compliance listing, the paired listing, the
//!   groups, the voucher types, the number read and the company's tax units,
//!   from the third round and the invoice round before the post (9 Oct, marks
//!   16 and 223 in both). So is the number read for a number the book uses, from the same day's
//!   second round (marks 15 and 223: between the rounds one voucher of
//!   another number was keyed, and the voucher it finds reads the same
//!   alteration id in both); the lab sent it as the number control's read,
//!   whose request is the same bytes. The company object the HSN/SAC check
//!   reads is the 12 Oct answer (`O`).
//! - The rate listing: the compliance listing with each ledger's GST rate and
//!   rounding, restricted to the invoice's ledgers by GUID (#1331) (`Q`).
//!   DERIVED: the code's request for these six ledgers was never sent to the
//!   lab; the answer served is the lab's 21 Oct 2026 answer to the request
//!   restricted to their parents, cut to the six (`rates_cut_to`, held equal to
//!   the lab's GUID answers of 31 Oct 2026 for five other ledgers). The ledger
//!   catalogue read in the same minute gives the party's bill-wise flag and the
//!   GUIDs. Other derived answers here are counted edits of the same answer: its
//!   ledger rows removed, or cut to another invoice's ledgers.
//! - The read-back: the invoice round's marks after the post (17 and 223) and
//!   its read-back of the posted invoice, before and after the post.
use super::*;
use crate::agent::agent_import::invoice::InvoiceJudge;
use crate::tally::approved_import::{InvoiceAnswers, InvoiceReadPlan};

fn utf16(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

/// A captured answer, served as Tally serves it.
fn answer(body: String) -> ScenarioPlan {
    ScenarioPlan::new(Fixture::SyntheticXml(body))
        .with_encoding(WireEncoding::Utf16LeNoBom)
        .with_framing(ResponseFraming::ContentLength)
}

fn status() -> ScenarioPlan {
    ScenarioPlan::new(Fixture::ProductStatus(
        tally_protocol_simulator::ProductStatus::TallyPrime,
    ))
}

/// A server over a simulator that answers `plans` in order, with the company
/// and its verified identity taken from that book's captured company list.
struct Lab {
    simulator: SequenceSimulator,
    server: Server,
    identity: crate::tally::VerifiedCompanyIdentity,
    company: bridge_tally_protocol::TallyCompany,
    _directory: tempfile::TempDir,
}

fn server_over(mut plans: Vec<ScenarioPlan>, company_list: &str, guid: &str) -> Lab {
    // One answer more than is asked for, so a request too many is counted
    // instead of refused.
    plans.push(answer(company_list.to_string()));
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(super::super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: simulator.address().port(),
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
    let companies = bridge_tally_protocol::parse_companies_from_collection(company_list).unwrap();
    let company = companies
        .iter()
        .find(|row| row.guid.as_deref() == Some(guid))
        .expect("the lab company")
        .clone();
    let identity = crate::tally::VerifiedCompanyIdentity::from_observed_companies(
        company.name.clone(),
        crate::tally::test_company_guid(guid),
        company.company_number.clone().unwrap(),
        company.books_from.clone().unwrap(),
        &companies,
    )
    .unwrap();
    Lab {
        simulator,
        server,
        identity,
        company,
        _directory: directory,
    }
}

/// The requests the simulator received, in order.
fn received(simulator: SequenceSimulator) -> Vec<tally_protocol_simulator::ObservedRequest> {
    simulator.cancel();
    simulator
        .finish()
        .unwrap()
        .into_iter()
        .filter(|request| !request.method.is_empty())
        .collect()
}

/// How many requests the simulator received.
fn sent(simulator: SequenceSimulator) -> usize {
    received(simulator).len()
}

// ---- BRIDGE PILOT LAB: the admission ----

const PILOT: &str = "BRIDGE PILOT LAB";

/// What one admission sends, in order: e company list, s status probe, m
/// marks, b book extent, c currencies, L the compliance listing, P the paired
/// listing, g groups, Q the listing with each ledger's GST rate and rounding,
/// restricted to the ledgers the invoice names, by GUID (#1331; DERIVED),
/// T voucher types, 1 to 9, x, y and z the number's month reads of the year
/// (April to March, row 2162-M1's answers; 5, August, is DERIVED:
/// `lab_numbers_august_without_0010`), C the company's tax units, O the company
/// object (the HSN/SAC check, once the classification admits);
/// U is the captured August, which holds `BP/26-27/0010`, K the empty
/// month's answer served for August (SYNTHETIC: a read that misses the rows),
/// and S September's answer served for August (SYNTHETIC: a read that misses
/// the control but holds one other Sales row).
///
/// The marks read; the ledger listing (its currency read inside two extents,
/// then its masters inside two more); then the three reads an invoice adds.
const ADMISSION_ORDER: &str = concat!(
    "emsmse",
    "ebsbscscsbsbse",
    "see",
    "bsbsLsLsPsPsgsgsbsbs",
    "ese",
    "eQsQse",
    "eTsTse",
    "e1s1se",
    "e2s2se",
    "e3s3se",
    "e4s4se",
    "e5s5se",
    "e6s6se",
    "e7s7se",
    "e8s8se",
    "e9s9se",
    "exsxse",
    "eysyse",
    "ezszse",
    "eCsCse",
    "eOsOse"
);

/// The requests the tests pin a read to, by sha256: the company's tax units
/// (`r16-tax-units.xml`, the request the code sends). The month reads are
/// pinned in `lab_number_months`.
const LAB_R16_SHA256: &str = "c763f19d79b1e1736ecd17578fe5f353f9b1c4d781382073286484749f181a38";
/// The rates read restricted to the lab invoice's ledgers by GUID (#1331): the
/// request the code renders, never sent to the lab with these six GUIDs. The
/// lab answered the same request naming five other ledgers on 31 Oct 2026, and
/// a test derives this pin from it (`LAB_INVOICE_GUID_RATES_SHA256`).
const LAB_Q1_SHA256: &str = super::LAB_INVOICE_GUID_RATES_SHA256;

/// The sha256 of each request sent where `order` has `letter`.
fn sent_as<'a>(
    order: &str,
    requests: &'a [tally_protocol_simulator::ObservedRequest],
    letter: char,
) -> Vec<&'a str> {
    order
        .chars()
        .zip(requests)
        .filter(|(sent, _)| *sent == letter)
        .map(|(_, request)| request.request_body_sha256.as_str())
        .collect()
}

/// The month of the year a month read's letter stands for, from 0 for April.
fn month_index(letter: char) -> usize {
    "123456789xyz".find(letter).expect("a month letter")
}

/// The sha256 of the month reads the lab sent, April to March.
fn month_shas() -> Vec<&'static str> {
    super::lab_number_months()
        .iter()
        .map(|month| month.2)
        .collect()
}

/// The sha256 of each month read sent where `order` has a month letter, in order.
fn months_sent<'a>(
    order: &str,
    requests: &'a [tally_protocol_simulator::ObservedRequest],
) -> Vec<&'a str> {
    order
        .chars()
        .zip(requests)
        .filter(|(sent, _)| "123456789xyzUKS".contains(*sent))
        .map(|(_, request)| request.request_body_sha256.as_str())
        .collect()
}

/// Each month's sha256 twice, as a paired read sends it.
fn month_shas_paired() -> Vec<&'static str> {
    month_shas()
        .into_iter()
        .flat_map(|sha| [sha, sha])
        .collect()
}

fn pilot_company_list() -> String {
    utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-extent.utf16le.xml"))
}

fn pilot_plan(letter: char) -> ScenarioPlan {
    let bytes: &[u8] = match letter {
        's' => return status(),
        'e' => return answer(pilot_company_list()),
        'm' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-before-post.utf16le.xml"),
        'b' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-book-extent.utf16le.xml"),
        'c' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-currencies.utf16le.xml"),
        // DERIVED: see `lab_invoice_listing`.
        'L' => super::lab_invoice_listing(),
        'P' => super::lab_invoice_balances(),
        'g' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-groups.utf16le.xml"),
        // DERIVED: see `lab_invoice_rates_hsn`.
        'Q' => super::lab_invoice_rates_hsn(),
        'O' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-object.utf16le.xml"),
        'T' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-voucher-types.utf16le.xml"),
        // DERIVED: see `lab_numbers_august_without_0010`.
        '5' => super::lab_numbers_august_without_0010(),
        month @ ('1'..='9' | 'x' | 'y' | 'z') => super::lab_number_months()[month_index(month)].3,
        'K' => super::lab_number_months()[0].3,
        'S' => super::lab_number_months()[5].3,
        'C' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-tax-units.utf16le.xml"),
        'M' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-after-post.utf16le.xml"),
        'R' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-post-dated-no.utf16le.xml"),
        'A' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-before-post.utf16le.xml"),
        'U' => super::lab_number_months()[4].3,
        other => panic!("unknown kind {other}"),
    };
    // DERIVED for the read-back: answered before the request fetched the
    // registration (see `with_registration`).
    match letter {
        'R' => answer(crate::agent::agent_import::invoice::with_registration(
            &utf16(bytes),
        )),
        _ => answer(utf16(bytes)),
    }
}

/// The ledger catalogue the build reads, as the pilot lab answered it on
/// 21 Oct 2026 (the file is the W18 book's, byte-equal to that answer and to
/// the one of 31 Oct 2026): the party's bill-wise flag and the GUIDs the rates
/// read names come from here.
fn pilot_catalogue() -> bridge_tally_protocol::StandardLedgerCatalogV2 {
    pilot_catalogue_of(&pilot_catalogue_text())
}

fn pilot_catalogue_text() -> String {
    utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-w18/w18-ledger-catalogue-v2.utf16le.xml"))
}

fn pilot_catalogue_of(text: &str) -> bridge_tally_protocol::StandardLedgerCatalogV2 {
    bridge_tally_protocol::parse_standard_ledger_catalog_v2_with_identities(
        text,
        PILOT,
        &pilot_lab_guid(),
    )
    .unwrap()
}

/// DERIVED, not Tally's bytes: the lab's 10 Oct catalogue with the row of
/// `ledger` put under the group `to`, which stands for the ledger regrouped (or
/// its group renamed) in Tally. Its one `PARENT` element is replaced and the
/// parent must have changed; nothing else differs.
fn pilot_catalogue_with_parent(
    ledger: &str,
    to: &str,
) -> bridge_tally_protocol::StandardLedgerCatalogV2 {
    pilot_catalogue_with_element(ledger, "PARENT", to)
}

/// DERIVED, not Tally's bytes: the lab's catalogue with the row of `ledger`
/// given the GUID `to`, which stands for the ledger deleted and another created
/// under its name and group. Its one `GUID` element is replaced and the GUID
/// must have changed; nothing else differs.
fn pilot_catalogue_with_guid(
    ledger: &str,
    to: &str,
) -> bridge_tally_protocol::StandardLedgerCatalogV2 {
    pilot_catalogue_with_element(ledger, "GUID", to)
}

/// The catalogue with the first `element` of `ledger`'s row set to `to`.
fn pilot_catalogue_with_element(
    ledger: &str,
    element: &str,
    to: &str,
) -> bridge_tally_protocol::StandardLedgerCatalogV2 {
    let text = pilot_catalogue_text();
    let row = format!("<LEDGER NAME=\"{ledger}\"");
    assert_eq!(text.matches(&row).count(), 1, "{ledger}");
    let start = text.find(&row).unwrap();
    let end = start + text[start..].find("</LEDGER>").unwrap();
    let open = start + text[start..end].find(&format!("<{element}")).unwrap();
    let from = open + text[open..end].find('>').unwrap() + 1;
    let to_end = from + text[from..end].find(&format!("</{element}>")).unwrap();
    assert_ne!(&text[from..to_end], to);
    let edited = format!("{}{to}{}", &text[..from], &text[to_end..]);
    pilot_catalogue_of(&edited)
}

fn pilot_lab() -> Lab {
    pilot_lab_over(ADMISSION_ORDER)
}

fn pilot_lab_over(order: &str) -> Lab {
    server_over(
        order.chars().map(pilot_plan).collect(),
        &pilot_company_list(),
        &pilot_lab_guid(),
    )
}

/// The pilot lab's tax units, as Tally answered the code's own request
/// (`pilot-lab-tax-units.utf16le.xml`, decoded).
fn pilot_tax_units() -> String {
    utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-tax-units.utf16le.xml"))
}

/// The captured tax units with each `(from, to, times)` applied, `from` having
/// to occur exactly `times` times: a derived answer is the capture with a
/// stated edit, never a hand-written one.
fn pilot_tax_units_edited(edits: &[(&str, &str, usize)]) -> String {
    let mut units = pilot_tax_units();
    for (from, to, times) in edits {
        assert_eq!(units.matches(from).count(), *times, "{from}");
        units = units.replace(from, to);
    }
    units
}

/// The pilot lab answering every read of `ADMISSION_ORDER` as captured, except
/// the read `kind`, which gets `body`.
fn pilot_lab_replacing(kind: char, body: String) -> Lab {
    pilot_lab_replacing_each(&[(kind, body)])
}

/// As [`pilot_lab_replacing`], for several reads.
fn pilot_lab_replacing_each(bodies: &[(char, String)]) -> Lab {
    pilot_lab_over_replacing(ADMISSION_ORDER, bodies)
}

/// The pilot lab answering `order`, with `bodies` for those reads.
fn pilot_lab_over_replacing(order: &str, bodies: &[(char, String)]) -> Lab {
    server_over(
        order
            .chars()
            .map(
                |letter| match bodies.iter().find(|(kind, _)| *kind == letter) {
                    Some((_, body)) => answer(body.clone()),
                    None => pilot_plan(letter),
                },
            )
            .collect(),
        &pilot_company_list(),
        &pilot_lab_guid(),
    )
}

/// The pilot lab answering as captured, except the tax-unit read, which gets
/// `units`.
fn pilot_lab_with_units(units: String) -> Lab {
    pilot_lab_replacing('C', units)
}

/// The answer to the rates read the code sends for the lab invoice: DERIVED
/// from the lab's own answer (`lab_invoice_rates_hsn`), its six ledgers' rows.
fn pilot_rate_listing() -> String {
    utf16(super::lab_invoice_rates_hsn())
}

/// DERIVED, not Tally's bytes: the captured rate listing with every ledger row
/// removed (the rows are counted, and there must be some), which is a complete
/// answer that lists no ledger.
fn pilot_rate_listing_without_ledgers() -> String {
    let mut listing = pilot_rate_listing();
    let mut removed = 0;
    while let Some(start) = listing.find("<LEDGER NAME=\"") {
        let end = start + listing[start..].find("</LEDGER>").unwrap() + "</LEDGER>".len();
        listing.replace_range(start..end, "");
        removed += 1;
    }
    assert!(removed > 0, "the capture lists no ledger");
    assert!(!listing.contains("<LEDGER "), "a ledger row is left");
    listing
}

/// The invoice the pilot lab's book took (`BP/26-27/0010`), to `party` under
/// the voucher type `filed`, as a caller sends it.
fn pilot_invoice(party: &str, filed: &str) -> ImportVoucher {
    serde_json::from_value(json!({
        "bridge_txn_id":"t1", "date":"20260801", "voucher_type":"Sales", "voucher_number":"BP/26-27/0010",
        "invoice":{"voucher_type_name":filed,"place_of_supply":"Rajasthan","round_off_ledger":"BRIDGE Round Off"},
        "entries":[
            {"ledger":party,"amount":"1051.00","side":"Dr"},
            {"ledger":"BRIDGE Svc 998313 5%","amount":"600.40","side":"Cr"},
            {"ledger":"BRIDGE Svc 998314 5%","amount":"400.40","side":"Cr"},
            {"ledger":"BRIDGE CGST 2.5%","amount":"25.02","side":"Cr"},
            {"ledger":"BRIDGE SGST 2.5%","amount":"25.02","side":"Cr"},
            {"ledger":"BRIDGE Round Off","amount":"0.16","side":"Cr"}
        ]
    }))
    .unwrap()
}

/// The admission of one invoice to `party` under the voucher type `filed`,
/// and the requests it sent. A refusal comes back as its code and the
/// ledger or value it names; a failed read as `FAILED` and its code.
async fn admit(
    party: &str,
    filed: &str,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    Vec<tally_protocol_simulator::ObservedRequest>,
) {
    admit_on(pilot_lab(), pilot_invoice(party, filed)).await
}

/// The admission of `voucher` on `lab`, and the requests it sent.
async fn admit_on(
    lab: Lab,
    mut voucher: ImportVoucher,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    Vec<tally_protocol_simulator::ObservedRequest>,
) {
    let outcome = match lab
        .server
        .admit_sales_invoice(&lab.identity, &mut voucher, &pilot_catalogue())
        .await
    {
        Ok(_) => Ok(()),
        Err(invoice::InvoiceAdmission::Refused(refusals)) => Err(refusals
            .into_iter()
            .map(|refusal| {
                (
                    refusal.code.as_str(),
                    match refusal.detail {
                        invoice::RefusalDetail::Nothing => String::new(),
                        invoice::RefusalDetail::Ledger(name) => name,
                        invoice::RefusalDetail::Value(value) => value,
                        invoice::RefusalDetail::ControlMissing(missing) => missing.batch_id,
                    },
                )
            })
            .collect()),
        Err(invoice::InvoiceAdmission::Failed(failure)) => {
            Err(vec![("FAILED", failure.code.clone())])
        }
    };
    (outcome, voucher, received(lab.simulator))
}

/// The listing is read by GUID (#1331): both sends of its two requests name the
/// six ledgers of the invoice and no other ledger of the book.
#[tokio::test]
async fn the_listing_asks_for_the_invoices_ledgers_and_no_other() {
    let (seen, _, received) = admit("BRIDGE Walk-in", "BRIDGE Sales").await;
    assert_eq!(seen, Ok(()));
    let catalogue = pilot_catalogue();
    let book = catalogue.catalog().identified_parents().collect::<Vec<_>>();
    assert!(book.len() > super::LAB_INVOICE_LEGS.len());
    let mut asked = 0;
    for (letter, request) in ADMISSION_ORDER.chars().zip(&received) {
        if !matches!(letter, 'L' | 'P') {
            continue;
        }
        asked += 1;
        let body = utf16(&request.request_body);
        for (name, guid, _) in &book {
            let named = super::LAB_INVOICE_LEGS.contains(name);
            assert_eq!(body.contains(*guid), named, "{letter} {name}");
        }
    }
    assert_eq!(asked, 4);
}

/// The read refuses an answer whose rows are not the ledgers it named, one short
/// or one over, by the typed cause, and the admission ends on it. DERIVED: the
/// lab's answers cut to one ledger fewer and to one more.
#[tokio::test]
async fn a_listing_of_another_size_than_the_ledgers_named_is_refused_at_the_read() {
    use crate::tally::connection::PartyLedgerMasterSourceValidationError as Refused;
    let short = &super::LAB_INVOICE_LEGS[..5];
    let mut over = super::LAB_INVOICE_LEGS.to_vec();
    over.push("BRIDGE Goods 18%");
    let over = over.as_slice();
    type Cause = fn(&Refused) -> bool;
    let cases: [(char, &[&str], Cause); 4] = [
        ('L', short, |refused| {
            matches!(
                refused,
                Refused::LedgerCountDiffers {
                    expected: 6,
                    observed: 5
                }
            )
        }),
        ('L', over, |refused| {
            matches!(
                refused,
                Refused::LedgerCountDiffers {
                    expected: 6,
                    observed: 7
                }
            )
        }),
        ('P', short, |refused| {
            matches!(refused, Refused::BalanceMissingMasterLedger)
        }),
        ('P', over, |refused| {
            matches!(refused, Refused::BalanceLedgerAbsentFromMasterEvidence)
        }),
    ];
    for (letter, legs, refused) in cases {
        let body = match letter {
            'L' => pilot_compliance_cut_to(legs),
            _ => pilot_paired_cut_to(legs),
        };
        let error = pilot_listing_answering(&[(letter, body.clone())])
            .await
            .unwrap_err();
        assert!(
            error
                .chain()
                .filter_map(|cause| cause.downcast_ref::<Refused>())
                .any(refused),
            "{letter} at {} ledgers: {error:#}",
            legs.len()
        );
        let (seen, ..) = admit_on(
            pilot_lab_replacing(letter, body),
            pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
        )
        .await;
        assert_eq!(
            seen,
            Err(vec![(
                "FAILED",
                "party_ledger_master_read_failed".to_string()
            )])
        );
    }
}

/// Each row of the listing is held to the catalogue the request was made from:
/// another ledger answering, a ledger renamed, and a ledger regrouped since the
/// catalogue was read are each refused on the row. DERIVED: the lab's answers
/// with the stated edit.
#[tokio::test]
async fn a_listing_row_that_is_not_the_catalogues_is_refused() {
    let compliance = pilot_compliance_cut_to(&super::LAB_INVOICE_LEGS);
    let paired = pilot_paired_cut_to(&super::LAB_INVOICE_LEGS);
    let mut other = super::LAB_INVOICE_LEGS.to_vec();
    other[5] = "BRIDGE Goods 18%";
    let renamed = |answer: &str| {
        assert_eq!(answer.matches("BRIDGE Round Off").count(), 2);
        answer.replace("BRIDGE Round Off", "BRIDGE Rounding")
    };
    let regrouped = |answer: &str| {
        let from = "<PARENT TYPE=\"String\">Indirect Expenses</PARENT>";
        assert_eq!(answer.matches(from).count(), 1);
        answer.replace(from, "<PARENT TYPE=\"String\">Indirect Incomes</PARENT>")
    };
    for (compliance, paired, cause) in [
        (
            pilot_compliance_cut_to(&other),
            pilot_paired_cut_to(&other),
            "ledger_scope_row_not_named",
        ),
        (
            renamed(&compliance),
            renamed(&paired),
            "ledger_scope_row_differs_from_catalogue",
        ),
        (
            regrouped(&compliance),
            regrouped(&paired),
            "ledger_scope_row_differs_from_catalogue",
        ),
    ] {
        let (seen, ..) = admit_on(
            pilot_lab_replacing_each(&[('L', compliance), ('P', paired)]),
            pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
        )
        .await;
        assert_eq!(
            seen,
            Err(vec![(
                "invoice_ledger_listing_rows_differ",
                cause.to_string()
            )])
        );
    }
}

/// What the build records of the pilot lab's invoice to its walk-in customer
/// under `BRIDGE Sales`: the type's GUID, an unregistered customer in the
/// company's state, not bill-wise.
fn pilot_observed() -> serde_json::Value {
    json!({
        "voucher_type_guid": format!("{}-000000ce", pilot_lab_guid()),
        "party_state":"Rajasthan", "party_registration_type":"Unregistered/Consumer",
        "party_bill_wise":false, "company_state":"Rajasthan",
        "sales_ledgers":["BRIDGE Svc 998313 5%","BRIDGE Svc 998314 5%"]
    })
}

/// The whole of one admission: 6 requests for the marks, 40 for the ledger
/// listing, 6 each for the voucher types and the twelve month reads of the
/// invoice number, then 6 each for the company's tax units and (once the
/// classification admits) the company object, in that order. Each case stops where its answer decides
/// it, which the request count shows. The invoice the pilot lab's book took,
/// to its walk-in customer under `BRIDGE Sales`, is admitted after every read
/// and records what it observed; a ledger of the book that is no customer,
/// named as the party, is refused by the classification after every read.
#[tokio::test]
async fn an_admission_makes_every_read_in_order_and_refuses_where_its_answer_decides() {
    let walk_in = "BRIDGE Walk-in";
    let goods = "BRIDGE Goods 18%";
    for (party, filed, outcome, requests) in [
        (walk_in, "BRIDGE Sales", Ok(()), 142),
        (
            goods,
            "BRIDGE Sales",
            Err(vec![
                ("invoice_sales_must_be_credit", goods),
                ("invoice_party_missing", ""),
            ]),
            136,
        ),
        // A type whose series is not Manual, and a type the book does not
        // have, stop before the number is read.
        (
            walk_in,
            "Sales",
            Err(vec![("invoice_voucher_type_numbering_not_manual", "Sales")]),
            58,
        ),
        (
            walk_in,
            "Sales Acc",
            Err(vec![("invoice_voucher_type_not_found", "Sales Acc")]),
            58,
        ),
    ] {
        // Naming a sales ledger as the party changes the ledgers the listing
        // and the rate read name: each answer is the lab's cut to them (DERIVED,
        // see `rates_cut_to`).
        let (seen, voucher, received) = if party == goods {
            let legs = [
                goods,
                "BRIDGE Svc 998313 5%",
                "BRIDGE Svc 998314 5%",
                "BRIDGE CGST 2.5%",
                "BRIDGE SGST 2.5%",
                "BRIDGE Round Off",
            ];
            let answer = super::rates_cut_to(
                &utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-scoped-hsn.utf16le.xml")),
                &legs,
            );
            admit_on(
                pilot_lab_replacing_each(&[
                    ('Q', answer),
                    ('L', pilot_compliance_cut_to(&legs)),
                    ('P', pilot_paired_cut_to(&legs)),
                ]),
                pilot_invoice(party, filed),
            )
            .await
        } else {
            admit(party, filed).await
        };
        let expected = outcome.map_err(|refusals| {
            refusals
                .into_iter()
                .map(|(code, detail)| (code, detail.to_string()))
                .collect::<Vec<_>>()
        });
        assert_eq!(seen, expected, "{party} under {filed}");
        assert_eq!(received.len(), requests, "{party} under {filed}");
        let observed = voucher.invoice.as_ref().unwrap().observed.as_ref();
        if expected.is_ok() {
            assert_eq!(
                serde_json::to_value(observed.unwrap()).unwrap(),
                pilot_observed()
            );
            // Both sends of the tax-unit read are the request the lab
            // sent, byte for byte, and so are both of each month read.
            assert_eq!(months_sent(ADMISSION_ORDER, &received), month_shas_paired());
            assert_eq!(
                sent_as(ADMISSION_ORDER, &received, 'C'),
                [LAB_R16_SHA256; 2]
            );
            assert_eq!(sent_as(ADMISSION_ORDER, &received, 'Q'), [LAB_Q1_SHA256; 2]);
        } else {
            assert!(observed.is_none(), "{party} under {filed}");
        }
    }
}

/// The company's registration is the admission's last read: a registration
/// the build cannot issue under is a refusal under its own code, and an answer
/// with no tax unit at all is a failed read, never "no registration". Both
/// come after every other read (136 requests) and record no observation. The
/// answers are the pilot lab's capture with one stated edit each.
#[tokio::test]
async fn a_company_registration_that_cannot_be_issued_under_is_refused_and_an_unread_one_fails() {
    let units = pilot_tax_units();
    let first = units.find("<TAXUNIT NAME=").unwrap();
    let end = units.rfind("</TAXUNIT>").unwrap() + "</TAXUNIT>".len();
    assert_eq!(units.matches("<TAXUNIT NAME=").count(), 2);
    for (answer, outcome) in [
        (
            // The one registration says Composition, not Regular.
            pilot_tax_units_edited(&[(
                "<REGISTRATIONTYPE>Regular",
                "<REGISTRATIONTYPE>Composition",
                1,
            )]),
            ("invoice_company_registration_not_regular", ""),
        ),
        (
            // Both tax units removed: nothing to read.
            format!("{}{}", &units[..first], &units[end..]),
            ("FAILED", "invoice_company_registration_unread"),
        ),
    ] {
        let (seen, voucher, requests) = admit_on(
            pilot_lab_with_units(answer),
            pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
        )
        .await;
        assert_eq!(seen, Err(vec![(outcome.0, outcome.1.to_string())]));
        assert_eq!(requests.len(), 136);
        assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    }
}

/// Row 2162-GY's company object answers (`pilot-lab-gy`, copies with the
/// company number replaced; see its PROVENANCE.md), served in place of the
/// pilot lab's: the one taken with the company's GST turned off refuses the
/// invoice under its own code once the object is read (142 requests, the whole
/// admission), with no observation, and the one taken before the change, on
/// the same book, admits it. An `ISGSTON` emptied or removed, which no answer
/// carried, is refused under the other code (marked as edits of the answer
/// before the change).
#[tokio::test]
async fn a_company_whose_gst_is_off_or_unstated_is_refused_by_name() {
    let before = utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-gy/gy-s2-company-object.utf16le.xml"));
    let off = utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-gy/gy-s4-company-object.utf16le.xml"));
    let element = "<ISGSTON TYPE=\"Logical\">Yes</ISGSTON>";
    assert_eq!(before.matches(element).count(), 1);
    assert_eq!(
        off.matches("<ISGSTON TYPE=\"Logical\">No</ISGSTON>")
            .count(),
        1
    );
    for (object, outcome) in [
        (before.clone(), Ok(())),
        (off, Err(vec![("invoice_company_gst_off", String::new())])),
        // Edits: no answer carried these.
        (
            before.replace(element, "<ISGSTON TYPE=\"Logical\"></ISGSTON>"),
            Err(vec![("invoice_company_gst_unstated", String::new())]),
        ),
        (
            before.replace(element, ""),
            Err(vec![("invoice_company_gst_unstated", String::new())]),
        ),
    ] {
        let (seen, voucher, requests) = admit_on(
            pilot_lab_replacing('O', object),
            pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
        )
        .await;
        assert_eq!(seen, outcome);
        assert_eq!(requests.len(), 142, "{outcome:?}");
        let observed = voucher.invoice.as_ref().unwrap().observed.as_ref();
        assert_eq!(observed.is_some(), outcome.is_ok(), "{outcome:?}");
    }
    assert!(crate::agent::refusal_remediation("invoice_company_gst_off")
        .is_some_and(|step| step.contains("GST is turned off for this company")));
    assert!(
        crate::agent::refusal_remediation("invoice_company_gst_unstated")
            .is_some_and(|step| step.contains("did not say whether GST is on"))
    );
}

/// The GST setting is judged first, by itself: with the company's minimum
/// HSN/SAC code length edited to 8 (marked as an edit; the answers read 4), the
/// answer before the change refuses every sales line as not measured, and the
/// answer with GST off, under the same edit, refuses the invoice under the GST
/// code alone, with no line refusal beside it.
#[tokio::test]
async fn the_gst_setting_refuses_by_itself_before_any_sales_line_is_judged() {
    let length = "<HSNCODELENGTH TYPE=\"Number\"> 4</HSNCODELENGTH>";
    let longer = "<HSNCODELENGTH TYPE=\"Number\"> 8</HSNCODELENGTH>";
    let edited = |bytes: &[u8]| {
        let text = utf16(bytes);
        assert_eq!(text.matches(length).count(), 1);
        text.replace(length, longer)
    };
    let before = edited(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-gy/gy-s2-company-object.utf16le.xml"));
    let off = edited(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-gy/gy-s4-company-object.utf16le.xml"));
    let (seen, _, _) = admit_on(
        pilot_lab_replacing('O', before),
        pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
    )
    .await;
    let lines = seen.expect_err("every sales line refused");
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|(code, ledger)| *code
        == "invoice_sales_ledger_hsn_source_not_measured"
        && !ledger.is_empty()));
    let (seen, voucher, requests) = admit_on(
        pilot_lab_replacing('O', off),
        pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
    )
    .await;
    assert_eq!(seen, Err(vec![("invoice_company_gst_off", String::new())]));
    assert_eq!(requests.len(), 142);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// A Regular customer whose GSTIN in force is the company's own is refused
/// once the registration is read (136 requests), with no observation: Tally
/// listed such an invoice as uncertain (section 9.16). The same customer under
/// another registration of the company's PAN, which Tally listed as included,
/// is admitted. The pair is the one the lab measured; the listing is the
/// captured one with the customer's registration row edited
/// (`lab_invoice_listing_with_walk_in_gstin`).
#[tokio::test]
async fn a_customer_holding_the_companys_own_gstin_is_refused_and_another_registration_is_admitted()
{
    let walk_in = "BRIDGE Walk-in";
    assert_eq!(pilot_tax_units().matches("08ZZZZZ0000Z1ZQ").count(), 2);
    for (gstin, outcome, requests) in [
        (
            "08ZZZZZ0000Z1ZQ",
            Err(vec![(
                "invoice_party_gstin_is_company_own",
                walk_in.to_string(),
            )]),
            136,
        ),
        ("08ZZZZZ0000Z3ZO", Ok(()), 142),
    ] {
        let (seen, voucher, sent) = admit_on(
            pilot_lab_replacing('L', super::lab_invoice_listing_with_walk_in_gstin(gstin)),
            pilot_invoice(walk_in, "BRIDGE Sales"),
        )
        .await;
        assert_eq!(seen, outcome, "{gstin}");
        assert_eq!(sent.len(), requests, "{gstin}");
        let observed = voucher.invoice.as_ref().unwrap().observed.as_ref();
        assert_eq!(observed.is_some(), outcome.is_ok(), "{gstin}");
    }
    assert!(
        crate::agent::refusal_remediation("invoice_party_gstin_is_company_own")
            .is_some_and(|step| step.contains("customer's GST registration details"))
    );
}

/// Tally's own answers to the rate read the code sends for this invoice's six
/// ledgers (lab row 2162-RW, 24 Nov 2026; protocol reference §12a.31), served
/// in place of the derived `Q`: the answer of a fresh load, and the answer
/// after the two service codes' voucher lists were opened from GSTR-1's HSN
/// summary, whose two service sales ledgers carry zero per-unit fields. Every
/// other answer is the 9 Oct set, so this is the later book's rate read beside
/// the earlier book's other reads. The invoice is admitted on both.
#[tokio::test]
async fn the_captured_zero_per_unit_rate_answer_is_admitted_as_the_plain_one_is() {
    let plain: &[u8] = include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-svc.utf16le.xml");
    let zero_per_unit: &[u8] = include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-svc-zero-per-unit.utf16le.xml");
    for (which, bytes) in [("plain", plain), ("zero per-unit", zero_per_unit)] {
        let (seen, _, _) = admit_on(
            pilot_lab_replacing('Q', utf16(bytes)),
            pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
        )
        .await;
        assert_eq!(seen, Ok(()), "{which}");
    }
}

/// A rate listing with no ledger row is a failed read under its own code, never
/// "this ledger has no rate": the company's ledgers were listed just before it.
/// The admission stops at that read (52 requests) and records no observation.
/// The answer is the lab's rate listing with its ledger rows removed.
#[tokio::test]
async fn an_empty_rate_listing_fails_the_admission_at_that_read() {
    let (seen, voucher, requests) = admit_on(
        pilot_lab_replacing('Q', pilot_rate_listing_without_ledgers()),
        pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
    )
    .await;
    assert_eq!(
        seen,
        Err(vec![(
            "FAILED",
            "invoice_ledger_rates_listing_empty".to_string()
        )])
    );
    assert_eq!(requests.len(), 52);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// The registration's state is the supplier's state that classification
/// compares the place of supply with: a registration in Haryana (its GSTIN of
/// that state, held in both places) refuses an invoice supplied in Rajasthan.
/// The answer is the pilot lab's capture with its GSTIN and state edited.
#[tokio::test]
async fn the_registrations_state_is_the_supplier_state_the_place_of_supply_is_checked_against() {
    let units = pilot_tax_units_edited(&[
        ("08ZZZZZ0000Z1ZQ", "06ZZZZZ0000Z1ZU", 2),
        ("<STATE>Rajasthan</STATE>", "<STATE>Haryana</STATE>", 1),
    ]);
    let (seen, _, requests) = admit_on(
        pilot_lab_with_units(units),
        pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
    )
    .await;
    let refusals = seen.expect_err("not refused");
    assert!(refusals
        .iter()
        .any(|(code, _)| *code == "invoice_place_of_supply_not_company_state"));
    assert_eq!(requests.len(), 136);
}

/// The same registration read as Composition at the re-read a post makes
/// before its approval window is refused under its own code, not as "a
/// master changed": the saved invoice, built when the registration was
/// Regular, meets an answer that is no longer one.
#[tokio::test]
async fn a_re_read_that_finds_the_registration_composition_is_refused_as_not_regular() {
    let lab = pilot_lab_with_units(pilot_tax_units_edited(&[(
        "<REGISTRATIONTYPE>Regular",
        "<REGISTRATIONTYPE>Composition",
        1,
    )]));
    let result = lab
        .server
        .recheck_sales_invoice(
            &lab.identity,
            &pilot_saved("BP/26-27/0010", true),
            &pilot_catalogue(),
        )
        .await;
    assert_eq!(
        result.err().map(|failure| failure.code),
        Some("invoice_company_registration_not_regular".to_string())
    );
    assert_eq!(sent(lab.simulator), 136);
}

/// A number the book already uses, on Tally's own answer: the number read for
/// `BP/26-27/0001` finds the book's first invoice (`BRIDGE Sales`, Sales
/// class), and the invoice is refused after that read, before the company's
/// tax units are read (64 requests). Both sends of the read are the lab's
/// `r10-number-control-k0.xml` with the e-invoice words added (DERIVED), and its
/// answer, captured without them, names no IRN, so the refusal claims none.
#[tokio::test]
async fn a_number_the_book_already_uses_is_refused_after_the_number_read() {
    // The book's first invoice is in the August answer.
    let order = ADMISSION_ORDER.to_string();
    let mut voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    voucher.voucher_number = Some("BP/26-27/0001".to_string());
    let (seen, voucher, requests) = admit_on(pilot_lab_over(&order), voucher).await;
    assert_eq!(
        seen,
        Err(vec![(
            "invoice_number_already_used",
            "BP/26-27/0001".to_string()
        )])
    );
    // Refused at August's answer: no later month is read.
    assert_eq!(requests.len(), order.find("e5s5se").unwrap() + 6);
    assert_eq!(months_sent(&order, &requests), month_shas_paired()[..10]);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// A number held by a Sales voucher with an IRN is refused under its own code.
/// DERIVED: the pilot lab answering as captured except August's month read,
/// which gets the e-invoice lab's answer for its number `1` (`einvoice-lab`),
/// whose Sales holder carries an IRN; the invoice is numbered `1`.
#[tokio::test]
async fn a_number_held_by_an_invoice_with_an_irn_is_refused_saying_so() {
    let order = ADMISSION_ORDER.to_string();
    let held = utf16(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab/number-read-irn-1.utf16le.xml"
    ));
    let mut voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    voucher.voucher_number = Some("1".to_string());
    let (seen, _, requests) =
        admit_on(pilot_lab_over_replacing(&order, &[('5', held)]), voucher).await;
    assert_eq!(
        seen,
        Err(vec![(
            "invoice_number_already_used_with_irn",
            "1".to_string()
        )])
    );
    assert_eq!(requests.len(), order.find("e5s5se").unwrap() + 6);
}

/// Every month of the year is judged, not only the two the lab found rows in.
/// SYNTHETIC placement: August's captured answer (`U`), which holds the book's
/// first invoice `BP/26-27/0001`, is served at each month in turn, and the
/// empty month (`K`) at August when August is not the month under test. The
/// invoice is numbered `bp/26-27/01`, which folds to the same number, so it is
/// refused at that month's answer and no later month is read.
#[tokio::test]
async fn a_number_held_in_any_month_of_the_year_is_refused_at_that_month() {
    for (index, letter) in "123456789xyz".chars().enumerate() {
        let mut order = ADMISSION_ORDER.replace("e5s5se", "eKsKse");
        let slot = if letter == '5' { 'K' } else { letter };
        order = order.replace(&format!("e{slot}s{slot}se"), "eUsUse");
        assert_eq!(order.matches("eUsUse").count(), 1, "{letter}");
        let mut voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
        voucher.voucher_number = Some("bp/26-27/01".to_string());
        let (seen, voucher, requests) = admit_on(pilot_lab_over(&order), voucher).await;
        assert_eq!(
            seen,
            Err(vec![(
                "invoice_number_already_used",
                "bp/26-27/01".to_string()
            )]),
            "month {letter}"
        );
        assert_eq!(
            requests.len(),
            order.find("eUsUse").unwrap() + 6,
            "month {letter}"
        );
        assert_eq!(
            months_sent(&order, &requests),
            month_shas_paired()[..2 * (index + 1)],
            "month {letter}"
        );
        assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    }
}

/// The re-read a post makes before its approval window, and again after it,
/// is a whole admission (136 requests when it reaches the company's tax units, 142
/// once the company object is read, which the admitted invoice does).
/// The invoice the build admitted, saved with what it observed, passes; saved
/// with an observation the re-read does not make (another type's GUID), it is
/// "a master changed"; and what refuses it comes back under its own code (a
/// type whose series is not Manual, 58 requests; a number the book uses by
/// the re-read, refused at its month, 88 requests), never as "a master changed".
#[tokio::test]
async fn a_re_read_is_a_whole_admission_and_its_refusal_keeps_its_own_code() {
    let mut other_type = pilot_observed();
    other_type["voucher_type_guid"] = json!(format!("{}-0000002c", pilot_lab_guid()));
    for (filed, number, order, observed, outcome, requests) in [
        (
            "BRIDGE Sales",
            "BP/26-27/0010",
            ADMISSION_ORDER,
            pilot_observed(),
            None,
            142,
        ),
        (
            "BRIDGE Sales",
            "BP/26-27/0010",
            ADMISSION_ORDER,
            other_type,
            Some("import_invoice_masters_changed"),
            142,
        ),
        (
            "Sales",
            "BP/26-27/0010",
            ADMISSION_ORDER,
            pilot_observed(),
            Some("invoice_voucher_type_numbering_not_manual"),
            58,
        ),
        (
            "BRIDGE Sales",
            "BP/26-27/0001",
            ADMISSION_ORDER,
            pilot_observed(),
            Some("invoice_number_already_used"),
            88,
        ),
    ] {
        let lab = pilot_lab_over(order);
        let mut saved = pilot_invoice("BRIDGE Walk-in", filed);
        saved.voucher_number = Some(number.to_string());
        saved.invoice.as_mut().unwrap().observed = Some(serde_json::from_value(observed).unwrap());
        let result = lab
            .server
            .recheck_sales_invoice(&lab.identity, &saved, &pilot_catalogue())
            .await;
        assert_eq!(
            result.err().map(|failure| failure.code),
            outcome.map(str::to_string),
            "{filed} {number}"
        );
        assert_eq!(sent(lab.simulator), requests, "{filed} {number}");
    }
}

// ---- BRIDGE PILOT LAB: the read-back ----

/// What a read-back sends, in order: the marks read (6 requests), then the
/// invoice by type and number (6). M is the marks after the post, R the
/// read-back of `BP/26-27/0010` after the post; before it, m is the marks and A
/// the same read-back (a complete envelope with no voucher).
const READBACK_ORDER: &str = "eMsMseeRsRse";
/// A clean read-back, then the number's twelve month reads sent again (72):
/// the months row 2162-M1 captured, with August answered by `U`, the captured
/// month that holds `BP/26-27/0010` once, on BRIDGE Sales.
const READBACK_THEN_NUMBER_ORDER: &str = concat!(
    "eMsMseeRsRse",
    "e1s1see2s2see3s3see4s4seeUsUsee6s6see7s7see8s8se",
    "e9s9seexsxseeysyseezszse"
);
const READBACK_BEFORE_ORDER: &str = "emsmseeAsAse";
/// The read-back of `BP/26-27/0010` with the GSTR-1 status fields, each line's
/// HSN/SAC, `ISPOSTDATED`, and the registration's `GSTREGISTRATION` and
/// `CMPGSTIN` (`RC-0010.xml` of the 2464-GN sheet, the request the code sends:
/// the 2162-S1 sheet's `R-0010.xml` with the last two names added; the lab
/// answered it on 10 Nov 2026).
const LAB_R12_SHA256: &str = "bd9717c7830df5217a21ef3d8f4fb1ffb1bc0bc150a7d66dc5cefe12ebe852b5";

/// The posted invoice the pilot lab's book took, as the build saved it.
fn pilot_saved(number: &str, observed: bool) -> ImportVoucher {
    let mut saved = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    saved.voucher_number = Some(number.to_string());
    if observed {
        saved.invoice.as_mut().unwrap().observed =
            Some(serde_json::from_value(pilot_observed()).unwrap());
    }
    saved
}

#[tokio::test]
async fn a_payment_with_invoice_detail_fails_before_read_back_and_month_reads() {
    let lab = pilot_lab_over(READBACK_THEN_NUMBER_ORDER);
    let mut saved = pilot_saved("BP/26-27/0010", true);
    saved.voucher_type = VoucherType::Payment;
    let (differences, ..) = lab
        .server
        .read_back_sales_invoice(&lab.identity, &lab.company, &saved)
        .await
        .expect("a read-back after a post is never an error");
    assert_eq!(differences, ["invoice_readback_failed"]);
    let requests = received(lab.simulator);
    assert_eq!(requests.len(), "eMsMse".len());
    assert!(sent_as(READBACK_THEN_NUMBER_ORDER, &requests, 'R').is_empty());
    assert!(months_sent(READBACK_THEN_NUMBER_ORDER, &requests).is_empty());
}

/// A posted invoice's read-back, on the pilot lab's answers: the marks are
/// read first (6 requests), then the invoice by type and number (6). The
/// read-back's answer before the post (a captured collection with no voucher)
/// is a difference, never a pass, and so is a saved invoice with no
/// observation, which sends nothing.
#[tokio::test]
async fn a_read_back_reads_the_marks_then_the_invoice_and_an_absent_invoice_is_a_difference() {
    for (observed, difference, requests) in [
        (true, "invoice_not_found", 12),
        (false, "invoice_not_observed", 0),
    ] {
        let lab = pilot_lab_over(READBACK_BEFORE_ORDER);
        let saved = pilot_saved("BP/26-27/0010", observed);
        let (differences, alter_id, guid, lines, _, _) = lab
            .server
            .read_back_sales_invoice(&lab.identity, &lab.company, &saved)
            .await
            .expect("a read-back after a post is never an error");
        assert_eq!(differences, [difference]);
        assert_eq!((alter_id, guid), (None, None));
        assert!(lines.is_empty());
        let requests_sent = received(lab.simulator);
        assert_eq!(requests_sent.len(), requests, "{difference}");
        if observed {
            assert_eq!(
                sent_as(READBACK_BEFORE_ORDER, &requests_sent, 'A'),
                [LAB_R12_SHA256; 2]
            );
        }
    }
}

/// The read-back's success path, through the server and on Tally's own bytes:
/// the invoice the pilot lab's book took, written here as the build saved it,
/// against the answer Tally gave to the read-back request after the post. No
/// difference, the voucher's own alter id and guid come back, and both sends
/// of the read are the request the lab sent (`r12-invoice-readback.xml`, by
/// sha256). The same answer against an invoice of another number (one the
/// book was read not to hold on 12 Oct 2026) differs in the number and in the
/// reference the number gives.
#[tokio::test]
async fn a_read_back_of_a_posted_invoice_finds_no_difference_on_its_captured_answer() {
    let mut read_bytes = Vec::new();
    for (number, expected, order) in [
        (
            "BP/26-27/0010",
            Vec::<&str>::new(),
            READBACK_THEN_NUMBER_ORDER,
        ),
        (
            "BP/26-27/0040",
            vec!["VOUCHERNUMBER", "REFERENCE"],
            READBACK_ORDER,
        ),
    ] {
        let lab = pilot_lab_over(order);
        let (differences, alter_id, guid, _, _, evidence) = lab
            .server
            .read_back_sales_invoice(&lab.identity, &lab.company, &pilot_saved(number, true))
            .await
            .expect("a read-back after a post is never an error");
        assert_eq!(differences, expected, "{number}");
        read_bytes.push(evidence.bytes);
        assert_eq!(alter_id.as_deref(), Some("17"), "{number}");
        assert_eq!(
            guid,
            Some(format!("{}-0000000b", pilot_lab_guid())),
            "{number}"
        );
        let requests = received(lab.simulator);
        assert_eq!(requests.len(), order.len(), "{number}");
        if number == "BP/26-27/0010" {
            assert_eq!(sent_as(order, &requests, 'R'), [LAB_R12_SHA256; 2]);
            // The month reads after the post are the build's month reads,
            // byte for byte, April to March.
            assert_eq!(months_sent(order, &requests), month_shas_paired());
        }
    }
    // The read-back's evidence counts the month reads after it: the two cases
    // share the marks and the read-back's answer, so they differ by exactly
    // the twelve month answers, each read twice.
    // August's answer `U` is the captured August.
    let months: usize = super::lab_number_months()
        .iter()
        .map(|month| month.3.len())
        .sum();
    assert_eq!(read_bytes[0] - read_bytes[1], months * 2);
}

/// The read-back walks the book's vouchers, so the voucher mark it reads first
/// bounds it as it bounds the build (#2740): a book past the mark is the
/// difference `invoice_readback_book_too_large` and the invoice is not read; a
/// book at the mark is read. The marks after the post (`M`) are answered by
/// [`pilot_marks`] (derived from the captured marks with the voucher count
/// replaced); every other answer is as captured, and
/// `BP/26-27/0040` keeps the read to `READBACK_ORDER` (no month reads).
#[tokio::test]
async fn a_read_back_of_a_book_past_the_voucher_mark_is_a_difference_and_reads_no_invoice() {
    for (vouchers, expected, requests, invoice_reads) in [
        (
            30_000,
            vec!["VOUCHERNUMBER", "REFERENCE"],
            READBACK_ORDER.len(),
            2,
        ),
        (
            30_001,
            vec!["invoice_readback_book_too_large"],
            "eMsMse".len(),
            0,
        ),
    ] {
        let lab = pilot_lab_over_replacing(READBACK_ORDER, &[('M', pilot_marks(vouchers, 223))]);
        let (differences, ..) = lab
            .server
            .read_back_sales_invoice(
                &lab.identity,
                &lab.company,
                &pilot_saved("BP/26-27/0040", true),
            )
            .await
            .expect("a read-back after a post is never an error");
        assert_eq!(differences, expected, "{vouchers}");
        let sent = received(lab.simulator);
        assert_eq!(sent.len(), requests, "{vouchers}");
        assert_eq!(
            sent_as(READBACK_ORDER, &sent, 'R').len(),
            invoice_reads,
            "{vouchers}"
        );
    }
}

// ---- BRIDGE PILOT LAB: the Sales stop ----

/// What the journal holds after the sent invoice's dispatch intent.
#[derive(Debug, Clone, Copy)]
enum Then {
    Nothing,
    Status(&'static str),
    Released,
}

/// The admission when the journal holds the pilot book's first invoice
/// (`BP/26-27/0001`, dated as the book holds it) sent, then `then` appended
/// after it, on a lab answering `order`: its outcome, and the requests sent.
async fn admission_after_a_sent_invoice(
    then: Then,
    order: &str,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    Vec<tally_protocol_simulator::ObservedRequest>,
) {
    let (outcome, _, requests) = admit_on(
        lab_after_a_sent_invoice(then, order),
        pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
    )
    .await;
    (outcome, requests)
}

/// The pilot lab answering `order`, with the journal of
/// `admission_after_a_sent_invoice`.
fn lab_after_a_sent_invoice(then: Then, order: &str) -> Lab {
    lab_after_a_sent_invoice_of(then, order, "BP/26-27/0001", "20260801")
}

/// As [`lab_after_a_sent_invoice`], the sent invoice numbered `number` and
/// dated `date`.
fn lab_after_a_sent_invoice_of(then: Then, order: &str, number: &str, date: &str) -> Lab {
    let lab = pilot_lab_over(order);
    let mut first = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    first.voucher_number = Some(number.to_string());
    first.date = bridge_tally_core::TallyDate::parse(date.to_string()).unwrap();
    journal_a_sent_invoice(&lab, first, then);
    lab
}

/// `lab`'s journal holding `first` (as transaction `t0`, dated as it is)
/// sent, then `then` appended after it.
fn journal_a_sent_invoice(lab: &Lab, mut first: ImportVoucher, then: Then) {
    first.bridge_txn_id = "t0".to_string();
    let date = first.date.as_str().to_string();
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":sentinel_batch_id(1),"identity_scheme":"batch_v1",
        "company_guid":pilot_lab_guid(),"endpoint_origin":"http://127.0.0.1:9000",
        "company":null,"txn_ids":["t0"],"date_from":date,"date_to":date,
        "sha256":"a".repeat(64),"built_at":"2026-08-01T00:00:00Z","status":"built",
        "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":7},
        "vouchers":[first]
    }))
    .unwrap();
    lab.server.append_import_ledger(&line).unwrap();
    {
        let _lock = lab.server.lock_import_admission().unwrap();
        lab.server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_native(
                &line,
                "c".repeat(64),
                uuid::Uuid::new_v4(),
            ))
            .unwrap();
        let record = match then {
            Then::Nothing => None,
            Then::Status(status) => Some(
                serde_json::from_value::<ledger::StatusRecord>(json!({
                    "record_type":"verification_status","batch_id":line.batch_id,
                    "batch_sha256":line.sha256,"status":status
                }))
                .unwrap(),
            ),
            Then::Released => Some(ledger::StatusRecord::stop_release(
                &line,
                ledger::ReleaseSeen::NotEstablished,
            )),
        };
        if let Some(record) = record {
            lab.server
                .append_import_record_while_admitted(&record)
                .unwrap();
        }
    }
}

/// A company with an invoice sent and not verified posted is refused before
/// any read of Tally, naming the batch. Once that batch reads verified, the
/// admission makes every read as before and no more: the verified invoice is
/// the number control, dated in August, so it is found in August's answer (the
/// book's first invoice), and the invoice is admitted. Once a person released
/// it instead, no invoice of the company stands as sent: the admission makes
/// the same reads, and the invoice is admitted.
#[tokio::test]
async fn an_admission_for_a_stopped_company_is_refused_before_any_read() {
    let stopped = Err(vec![("invoice_company_stopped", sentinel_batch_id(1))]);
    for then in [Then::Nothing, Then::Status("verification_incomplete")] {
        let (outcome, requests) = admission_after_a_sent_invoice(then, ADMISSION_ORDER).await;
        assert_eq!(outcome, stopped, "{then:?}");
        assert_eq!(requests.len(), 0, "{then:?}");
    }
    let (outcome, requests) = admission_after_a_sent_invoice(Then::Released, ADMISSION_ORDER).await;
    assert_eq!(outcome, Ok(()));
    assert_eq!(requests.len(), ADMISSION_ORDER.len());
    // The twelve month reads are followed by the company's tax units.
    assert_eq!(months_sent(ADMISSION_ORDER, &requests), month_shas_paired());
    assert_eq!(
        sent_as(ADMISSION_ORDER, &requests, 'C'),
        [LAB_R16_SHA256; 2]
    );
    let (outcome, requests) =
        admission_after_a_sent_invoice(Then::Status("posted_verified"), ADMISSION_ORDER).await;
    assert_eq!(outcome, Ok(()));
    assert_eq!(requests.len(), ADMISSION_ORDER.len());
    assert_eq!(months_sent(ADMISSION_ORDER, &requests), month_shas_paired());
    assert_eq!(
        sent_as(ADMISSION_ORDER, &requests, 'C'),
        [LAB_R16_SHA256; 2]
    );
}

/// August's month read, which holds the control, answered with no voucher
/// (SYNTHETIC pairing: the lab's empty month answer in August's place). The
/// build is refused once the twelve months are read, before the company's tax
/// units are read; the refusal names the verified batch that holds the
/// control invoice, and its data says what the answer held: no Sales row,
/// and no record of the control's GUID to look for (the batch's verdict bound
/// none). Served September's answer instead (SYNTHETIC), the count is that
/// answer's one Sales row: it is August's slot that is judged.
#[tokio::test]
async fn a_control_the_read_does_not_find_refuses_the_build_naming_its_batch() {
    let missing = ADMISSION_ORDER.replace("e5s5se", "eKsKse");
    let (outcome, requests) =
        admission_after_a_sent_invoice(Then::Status("posted_verified"), &missing).await;
    assert_eq!(
        outcome,
        Err(vec![(
            "invoice_number_control_missing",
            sentinel_batch_id(1)
        )])
    );
    assert_eq!(requests.len(), missing.find("eCsCse").unwrap());
    assert_eq!(months_sent(&missing, &requests), month_shas_paired());
    assert!(sent_as(&missing, &requests, 'C').is_empty());
    for (august, sales_rows) in [("eKsKse", 0), ("eSsSse", 1)] {
        let order = ADMISSION_ORDER.replace("e5s5se", august);
        let lab = lab_after_a_sent_invoice(Then::Status("posted_verified"), &order);
        let mut voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
        let Err(invoice::InvoiceAdmission::Refused(refusals)) = lab
            .server
            .admit_sales_invoice(&lab.identity, &mut voucher, &pilot_catalogue())
            .await
        else {
            panic!("{august}: not refused");
        };
        let refusals: Vec<_> = refusals.iter().map(|refusal| refusal.to_json()).collect();
        assert_eq!(refusals.len(), 1, "{august}: {refusals:?}");
        assert_eq!(
            refusals[0]["control"],
            json!({"voucher_number": "BP/26-27/0001", "date": "20260801",
                   "sales_rows_in_answer": sales_rows, "guid_in_answer": "not_recorded"}),
            "{august}"
        );
    }
}

/// A verified invoice dated in the year before the invoice's is the number
/// control, and is looked for in a read of its own month after the year's
/// twelve. That read answered with no voucher (SYNTHETIC pairing: the lab's
/// empty April answer in its place, as `K`), the build is refused naming the
/// control's batch, before the company's tax units are read.
#[tokio::test]
async fn a_control_from_the_year_before_is_read_in_its_own_month_and_refuses_when_missing() {
    let order = ADMISSION_ORDER.replace("ezszse", "ezszseeKsKse");
    assert_eq!(order.len(), ADMISSION_ORDER.len() + 6);
    let lab = lab_after_a_sent_invoice_of(
        Then::Status("posted_verified"),
        &order,
        "BP/25-26/0009",
        "20260315",
    );
    let (outcome, _, requests) =
        admit_on(lab, pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales")).await;
    assert_eq!(
        outcome,
        Err(vec![(
            "invoice_number_control_missing",
            sentinel_batch_id(1)
        )])
    );
    assert_eq!(requests.len(), order.find("eCsCse").unwrap());
}

// ---- #1331: the rate read is restricted to the invoice's ledgers ----

/// The rate read of an admission names the invoice's ledgers by GUID (#1331):
/// both sends of it (the read and its repeat) are that request, and no other
/// request of the admission is.
#[tokio::test]
async fn the_rate_read_is_restricted_to_the_invoices_ledgers() {
    let (seen, _, requests) = admit("BRIDGE Walk-in", "BRIDGE Sales").await;
    assert_eq!(seen, Ok(()));
    assert_eq!(sent_as(ADMISSION_ORDER, &requests, 'Q'), [LAB_Q1_SHA256; 2]);
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.request_body_sha256 == LAB_Q1_SHA256)
            .count(),
        2
    );
}

/// An answer to the rate read that is not the scope's rows is a refusal under
/// its own code, and nothing more is read after it (the admission stops at the
/// first pair of that read). SYNTHETIC answer: the lab's own answer to the
/// unfiltered rates read of the same book (`pilot-lab-ledger-rates-whole-10oct`,
/// 15 rows, four more than the scope's 11) served for the scoped request; it
/// stands for a filter that did not hold, and is not Tally's answer to one.
#[tokio::test]
async fn a_rate_answer_that_is_not_the_scopes_rows_is_refused_and_ends_the_admission() {
    let (seen, voucher, requests) = admit_on(
        pilot_lab_replacing('Q', utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-whole-10oct.utf16le.xml"))),
        pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"),
    )
    .await;
    assert_eq!(
        seen,
        Err(vec![(
            "invoice_ledger_rates_rows_differ",
            "ledger_scope_row_count_differs".to_string()
        )])
    );
    // Through the rate read's second send and its closing bracket: no voucher
    // type, number or registration read follows.
    assert_eq!(requests.len(), ADMISSION_ORDER.rfind('Q').unwrap() + 3);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// An invoice naming a ledger the catalogue does not hold is refused before
/// the first request, because its scope cannot be planned.
#[tokio::test]
async fn an_invoice_naming_a_ledger_the_catalogue_lacks_is_refused_before_any_request() {
    let (seen, voucher, requests) = admit("BRIDGE No Such Ledger", "BRIDGE Sales").await;
    assert_eq!(
        seen,
        Err(vec![(
            "invoice_ledger_not_observed",
            "BRIDGE No Such Ledger".to_string()
        )])
    );
    assert_eq!(requests.len(), 0);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

// ---- #1337: what the endpoint queue is handed, and when it refuses ----

fn plan_of(voucher: &ImportVoucher, control: &ledger::NumberControl) -> InvoiceReadPlan {
    plan_of_in(voucher, control, &pilot_catalogue())
}

fn plan_of_in(
    voucher: &ImportVoucher,
    control: &ledger::NumberControl,
    catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
) -> InvoiceReadPlan {
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    InvoiceJudge {
        identity: &identity,
        voucher,
        catalogue,
        control,
    }
    .plan(today())
    .unwrap()
}

/// The day the plans here are made on.
fn today() -> bridge_tally_core::TallyDate {
    bridge_tally_core::TallyDate::parse("20261010".to_string()).unwrap()
}

fn known_control() -> ledger::NumberControl {
    ledger::NumberControl::Known {
        batch_id: "bridge-00000000-0000-4000-8000-000000000001".to_string(),
        number: "BP/26-27/0009".to_string(),
        date: "20260801".to_string(),
        guid: None,
    }
}

/// A control dated in the financial year before the invoice's, which has a
/// read of its own month.
fn prior_year_control() -> ledger::NumberControl {
    ledger::NumberControl::Known {
        batch_id: "bridge-00000000-0000-4000-8000-000000000001".to_string(),
        number: "BP/25-26/0009".to_string(),
        date: "20260315".to_string(),
        guid: None,
    }
}

/// The queue sends the plan it was handed and judges its answers as the answers
/// of this invoice's admission, so a plan that is another invoice's is a wiring
/// fault, refused before any answer is judged.
#[test]
fn a_plan_that_is_not_the_invoices_does_not_fit_it() {
    use crate::tally::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let plan = plan_of(&voucher, &ledger::NumberControl::NoneStanding);
    assert_eq!(invoice::fit_plan(&plan, &plan), Ok(()));
    // The number's reads are its year's months and name no number, so another
    // number of the same year makes the same plan (the judge compares the
    // invoice's own number with their answers); another financial year is
    // another invoice's plan. The voucher type is judged, not requested.
    let mut other_number = voucher.clone();
    other_number.voucher_number = Some("BP/26-27/0011".to_string());
    assert_eq!(
        invoice::fit_plan(
            &plan,
            &plan_of(&other_number, &ledger::NumberControl::NoneStanding)
        ),
        Ok(())
    );
    let mut other_year = voucher.clone();
    other_year.date = bridge_tally_core::TallyDate::parse("20270510".to_string()).unwrap();
    let carried = plan_of(&other_year, &ledger::NumberControl::NoneStanding);
    assert_eq!(
        invoice::fit_plan(&plan, &carried),
        Err(AdmissionInconsistent),
        "{other_year:?}"
    );
    // The company is held to the invoice too.
    let mut other_company = plan.clone();
    other_company.company_name = "ANOTHER LAB".to_string();
    assert_eq!(
        invoice::fit_plan(&plan, &other_company),
        Err(AdmissionInconsistent),
        "{other_company:?}"
    );
    // The day the listing is read as of is held too, but a plan made on another
    // day is a clock that moved, not a fault: it is named as such.
    let mut later = plan.clone();
    later.listing_as_of = bridge_tally_core::TallyDate::parse("20261011".to_string()).unwrap();
    assert_eq!(
        invoice::fit_plan(&plan, &later),
        Err(
            crate::tally::approved_import::ApprovedImportAdmissionError::InvoiceMastersChanged {
                field: "listing_date"
            }
        )
    );
}

/// Each request the invoice alone decides is held by itself: a plan that
/// differs from the invoice's in only one of them is a wiring fault. Each is
/// made to differ by putting another of the plan's requests in its place, a
/// plan no build makes.
#[test]
fn a_plan_differing_in_any_one_request_the_invoice_decides_does_not_fit_it() {
    use crate::tally::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let plan = plan_of(&voucher, &ledger::NumberControl::NoneStanding);
    let other = &plan.rates;
    for field in [
        "voucher_types",
        "number",
        "registration",
        "company_hsn",
        "group_hsn",
    ] {
        let mut carried = plan.clone();
        let request = match field {
            "voucher_types" => &mut carried.voucher_types,
            "number" => &mut carried.number[0],
            "registration" => &mut carried.registration,
            "company_hsn" => &mut carried.company_hsn,
            _ => &mut carried.group_hsn,
        };
        *request = other.clone();
        assert_ne!(format!("{carried:?}"), format!("{plan:?}"), "{field}");
        assert_eq!(
            invoice::fit_plan(&plan, &carried),
            Err(AdmissionInconsistent),
            "{field}"
        );
    }
}

/// The journal's control moved between the plan and the queue (another invoice
/// verified, or the control released): a change, named, not a wiring fault.
#[test]
fn a_number_control_that_moved_since_the_plan_is_a_change_not_a_fault() {
    use crate::tally::approved_import::ApprovedImportAdmissionError::InvoiceMastersChanged;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    // A control dated in the invoice's year is looked for in that month's
    // answer, so it adds no read; one dated in the year before has a read of
    // its own month.
    assert!(plan_of(&voucher, &known_control()).number_control.is_none());
    let with_control = plan_of(&voucher, &prior_year_control());
    let without = plan_of(&voucher, &ledger::NumberControl::NoneStanding);
    assert!(with_control.number_control.is_some() && without.number_control.is_none());
    for (wanted, carried) in [(&with_control, &without), (&without, &with_control)] {
        assert_eq!(
            invoice::fit_plan(wanted, carried),
            Err(InvoiceMastersChanged {
                field: "number_control"
            })
        );
    }
}

/// The rates request names the invoice's ledgers by GUID (#1331), so a named
/// ledger regrouped, or its group renamed, between the plan's catalogue and the
/// queue's leaves the request as it was; the plan's record of each named
/// ledger's parent changes, and that is a master that changed, named as such,
/// not a wiring fault. Every other request of the two plans is equal. The
/// catalogues differ by a counted edit (DERIVED).
#[test]
fn a_ledger_regrouped_since_the_plan_is_a_change_not_a_fault() {
    use crate::tally::approved_import::ApprovedImportAdmissionError::InvoiceMastersChanged;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let control = ledger::NumberControl::NoneStanding;
    let planned = plan_of(&voucher, &control);
    for (ledger, to) in [
        // Moved into another group.
        ("BRIDGE Walk-in", "Cash-in-Hand"),
        // Its group renamed.
        ("BRIDGE Walk-in", "Sundry Debtors (old)"),
        // A sales ledger moved to a group of its own.
        ("BRIDGE Svc 998313 5%", "Services Sold"),
        // A sales ledger moved to a group another named ledger is under.
        ("BRIDGE Svc 998313 5%", "Indirect Expenses"),
    ] {
        let later = plan_of_in(&voucher, &control, &pilot_catalogue_with_parent(ledger, to));
        assert_eq!(planned.rates, later.rates, "{ledger} under {to}");
        assert_ne!(
            planned.ledger_parents, later.ledger_parents,
            "{ledger} under {to}"
        );
        assert_eq!(planned.number, later.number);
        assert_eq!(planned.voucher_types, later.voucher_types);
        assert_eq!(planned.registration, later.registration);
        for (wanted, carried) in [(&later, &planned), (&planned, &later)] {
            assert_eq!(
                invoice::fit_plan(wanted, carried),
                Err(InvoiceMastersChanged {
                    field: "ledger_scope"
                }),
                "{ledger} under {to}"
            );
        }
    }
    // A ledger the invoice does not name, regrouped, changes nothing the plan
    // carries.
    let unnamed = plan_of_in(
        &voucher,
        &control,
        &pilot_catalogue_with_parent("BRIDGE Svc 998315 5%", "Indirect Expenses"),
    );
    assert_eq!(planned.rates, unnamed.rates);
    assert_eq!(planned.ledger_parents, unnamed.ledger_parents);
    assert_eq!(invoice::fit_plan(&planned, &unnamed), Ok(()));
}

/// The queue's listing names the plan's ledgers, so a plan with other ledgers
/// is a scope that moved, whatever else it carries.
#[test]
fn a_listing_of_other_ledgers_than_the_plans_is_a_change_not_a_fault() {
    use crate::tally::approved_import::ApprovedImportAdmissionError::InvoiceMastersChanged;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let planned = plan_of(&voucher, &ledger::NumberControl::NoneStanding);
    let mut carried = plan_of(&voucher, &ledger::NumberControl::NoneStanding);
    let guids = planned.listing_ledgers.guids();
    carried.listing_ledgers =
        bridge_tally_protocol::ledger_guid_part::LedgerGuidPart::new(guids[1..].iter().cloned())
            .unwrap();
    assert_eq!(
        invoice::fit_plan(&planned, &carried),
        Err(InvoiceMastersChanged {
            field: "ledger_scope"
        })
    );
}

/// A named ledger replaced under its name between the plan's catalogue and
/// the queue's (deleted, and another created with the same name and group):
/// its GUID, and so the rates request and the GUIDs the parents are recorded
/// under, differ, while every request the invoice alone decides and every
/// group are equal. That is a master
/// that changed, named `ledger_scope`, not a wiring fault. The catalogues
/// differ by a counted edit (DERIVED).
#[test]
fn a_ledger_replaced_under_its_name_since_the_plan_is_a_change_not_a_fault() {
    use crate::tally::approved_import::ApprovedImportAdmissionError::InvoiceMastersChanged;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let control = ledger::NumberControl::NoneStanding;
    let planned = plan_of(&voucher, &control);
    let replaced = plan_of_in(
        &voucher,
        &control,
        &pilot_catalogue_with_guid(
            "BRIDGE Walk-in",
            "6b43e498-430c-4d5c-bfef-d32e2ab93c85-000000ff",
        ),
    );
    assert_ne!(planned.rates, replaced.rates);
    // The parent the plan records is held by GUID, so that record differs too,
    // though the groups the ledgers sit under did not.
    assert_ne!(planned.ledger_parents, replaced.ledger_parents);
    let parents = |plan: &InvoiceReadPlan| {
        plan.ledger_parents
            .iter()
            .map(|(_, parent)| parent.clone())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(parents(&planned), parents(&replaced));
    assert_eq!(planned.company_name, replaced.company_name);
    assert_eq!(planned.number, replaced.number);
    assert_eq!(planned.voucher_types, replaced.voucher_types);
    assert_eq!(planned.registration, replaced.registration);
    for (wanted, carried) in [(&replaced, &planned), (&planned, &replaced)] {
        assert_eq!(
            invoice::fit_plan(wanted, carried),
            Err(InvoiceMastersChanged {
                field: "ledger_scope"
            })
        );
    }
}

/// An invoice and its reads go to the queue together or not at all.
#[test]
fn an_invoice_without_reads_and_reads_without_an_invoice_are_refused_unseen() {
    use crate::tally::approved_import::{
        ApprovedImportAdmissionError::AdmissionInconsistent, QueuedInvoice,
    };
    let invoice_voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let journal: ImportVoucher = serde_json::from_value(json!({
        "bridge_txn_id":"j1", "date":"20260801", "voucher_type":"Journal",
        "entries":[
            {"ledger":"BRIDGE Walk-in","amount":"10.00","side":"Dr"},
            {"ledger":"BRIDGE Svc 998313 5%","amount":"10.00","side":"Cr"}
        ]
    }))
    .unwrap();
    let control = known_control();
    let plan = plan_of(&invoice_voucher, &control);
    let answers = InvoiceAnswers::default();
    let queued = || {
        Some(QueuedInvoice {
            plan: &plan,
            answers: &answers,
        })
    };
    let vouchers = [invoice_voucher.clone()];
    let journals = [journal.clone()];
    // A batch with no invoice carries none of it.
    assert!(matches!(
        invoice::queued_invoice_for(&journals, None, None),
        Ok(None)
    ));
    // An invoice with no reads, with reads and no control, or with a control
    // and no reads.
    for (invoice, control) in [(None, None), (queued(), None), (None, Some(&control))] {
        assert_eq!(
            invoice::queued_invoice_for(&vouchers, invoice, control).err(),
            Some(AdmissionInconsistent)
        );
    }
    // Reads and a control with no invoice in the batch, or with two vouchers.
    for batch in [&journals[..], &[invoice_voucher.clone(), journal][..]] {
        assert_eq!(
            invoice::queued_invoice_for(batch, queued(), Some(&control)).err(),
            Some(AdmissionInconsistent)
        );
    }
    // The whole set is admitted.
    assert!(matches!(
        invoice::queued_invoice_for(&vouchers, queued(), Some(&control)),
        Ok(Some(_))
    ));
}

/// The judge names the answer it needs next, in the order the admission reads,
/// and a book with many masters needs nothing more: the listing names the
/// invoice's ledgers, so no count sizes it (#1331).
#[test]
fn the_judge_asks_for_the_marks_first_and_the_listing_whatever_the_master_mark() {
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let catalogue = pilot_catalogue();
    let control = ledger::NumberControl::NoneStanding;
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let judge = InvoiceJudge {
        identity: &identity,
        voucher: &voucher,
        catalogue: &catalogue,
        control: &control,
    };
    let needs = |answers: &InvoiceAnswers| match judge.judge(answers) {
        Err(invoice::Verdict::Need(need)) => need,
        other => panic!("{other:?}"),
    };
    let mut answers = InvoiceAnswers::default();
    assert_eq!(needs(&answers), invoice::Need::Marks);
    answers.marks = Some(pilot_marks(16, 223));
    assert_eq!(needs(&answers), invoice::Need::Listing);
    answers.marks = Some(pilot_marks(16, 900_000));
    assert_eq!(needs(&answers), invoice::Need::Listing);
}

#[test]
fn a_payment_with_invoice_detail_cannot_plan_a_number_read() {
    let mut voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    voucher.voucher_type = VoucherType::Payment;
    let catalogue = pilot_catalogue();
    let control = ledger::NumberControl::NoneStanding;
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let judge = InvoiceJudge {
        identity: &identity,
        voucher: &voucher,
        catalogue: &catalogue,
        control: &control,
    };
    assert!(matches!(
        judge.request(invoice::Need::Number(0)),
        Err(invoice::Verdict::Failed(code)) if code.as_str() == "invoice_read_plan_inconsistent"
    ));
}

/// `admit_queued_invoice` holds the plan the queue sent to the invoice's own
/// before it judges any answer (#1337). The answers here are ones the judge
/// refuses whatever plan stands beside them (the book is over the voucher mark),
/// so a plan that does not fit is refused as a plan, not by the judge, and the
/// call that checks it is pinned: without it each case below would come back as
/// the judge's refusal. It is pure, so nothing is sent.
#[test]
fn the_queue_refuses_a_plan_that_does_not_fit_before_judging_any_answer() {
    use crate::tally::approved_import::{
        ApprovedImportAdmissionError::{
            AdmissionInconsistent, InvoiceMastersChanged, InvoiceRefused,
        },
        QueuedInvoice,
    };
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let catalogue = pilot_catalogue();
    let answers = InvoiceAnswers {
        marks: Some(pilot_marks(30_001, 223)),
        ..InvoiceAnswers::default()
    };
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let never = ledger::NumberControl::NoneStanding;
    // A control with a read of its own: one dated in the year changes no read.
    let known = prior_year_control();
    let admit = |carried: &InvoiceReadPlan, control: &ledger::NumberControl| {
        invoice::admit_queued_invoice(
            &voucher,
            &identity,
            &catalogue,
            control,
            &today(),
            &QueuedInvoice {
                plan: carried,
                answers: &answers,
            },
        )
    };
    // The plan that fits is judged: the judge refuses these answers itself.
    assert_eq!(
        admit(&plan_of(&voucher, &never), &never),
        Err(InvoiceRefused {
            code: "invoice_book_too_many_vouchers".to_string()
        })
    );
    // Another invoice's plan (another financial year's reads) is a wiring
    // fault, whatever the answers say.
    let mut other = voucher.clone();
    other.date = bridge_tally_core::TallyDate::parse("20270510".to_string()).unwrap();
    assert_eq!(
        admit(&plan_of(&other, &never), &never),
        Err(AdmissionInconsistent)
    );
    // A plan made on another day (midnight fell between the last re-read and
    // the queue) is named by its date, not taken for a wiring fault, whatever
    // the answers say.
    let mut yesterdays = plan_of(&voucher, &never);
    yesterdays.listing_as_of = bridge_tally_core::TallyDate::parse("20261009".to_string()).unwrap();
    assert_eq!(
        admit(&yesterdays, &never),
        Err(InvoiceMastersChanged {
            field: "listing_date"
        })
    );
    // A control that moved either way since the plan is a named change.
    for (carried, now) in [(&never, &known), (&known, &never)] {
        assert_eq!(
            admit(&plan_of(&voucher, carried), now),
            Err(InvoiceMastersChanged {
                field: "number_control"
            })
        );
    }
}

/// The pilot invoice as a Credit Note of 20 Aug 2026 into the predefined
/// `Credit Note` type, against `number` of `date`: every leg on the other side.
fn pilot_note(number: &str, date: &str) -> ImportVoucher {
    let mut voucher = pilot_invoice("BRIDGE Walk-in", "Credit Note");
    voucher.voucher_type = VoucherType::CreditNote;
    voucher.date = bridge_tally_core::TallyDate::parse("20260820".to_string()).unwrap();
    voucher.voucher_number = Some("CN/26-27/0001".to_string());
    for entry in &mut voucher.entries {
        entry.side = match entry.side {
            EntrySide::Dr => EntrySide::Cr,
            EntrySide::Cr => EntrySide::Dr,
        };
    }
    voucher.invoice.as_mut().unwrap().original_invoice =
        serde_json::from_value(json!({"number": number, "date": date})).unwrap();
    voucher
}

/// The sha256 of a planned request as the transport sends it (UTF-16LE with
/// its mark), the form `lab_number_months` pins.
fn sent_sha(request: &crate::tally::agent_read_request::AgentReadRequest) -> String {
    let sent = [0xFF, 0xFE]
        .into_iter()
        .chain(
            request
                .clone()
                .into_xml()
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        )
        .collect::<Vec<u8>>();
    crate::agent::sha256_hex(&sent)
}

/// A note's plan carries the read of its original invoice's month (#2346):
/// the Sales-class request row 2162-M1 sent for August 2026, byte for byte. It
/// is a read of its own beside the note's own August read, which carries the
/// note's class. A Sales invoice's plan carries none, so its reads are the
/// ones they were.
#[test]
fn a_notes_plan_reads_its_originals_month_as_sales_and_a_sales_plan_does_not() {
    let never = ledger::NumberControl::NoneStanding;
    let plan = plan_of(&pilot_note("BP/26-27/0010", "20260801"), &never);
    let original = plan.original_invoice.as_ref().expect("a note's original");
    assert_eq!(sent_sha(original), super::lab_number_months()[4].2);
    assert_ne!(sent_sha(&plan.number[4]), super::lab_number_months()[4].2);
    assert_ne!(original, &plan.number[4]);
    // The month of the original's date: one of 20 or of 31 Aug 2026 is read
    // by the same request as one of 1 Aug 2026.
    for date in ["20260820", "20260831"] {
        assert_eq!(
            plan_of(&pilot_note("BP/26-27/0041", date), &never).original_invoice,
            plan.original_invoice
        );
    }
    let sales = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    assert!(plan_of(&sales, &never).original_invoice.is_none());
}

/// The judge asks for a note's original after the marks and before the
/// listing, and judges it as it arrives (#2346): a live original lets it ask
/// for the listing; one the book does not hold, or holds cancelled, refuses
/// the note under its own code; an answer that cannot be read fails it. The
/// queue judges the same answers by the same rule, and a plan whose original
/// read is not the note's own is a wiring fault. Pure: nothing is sent.
#[test]
fn the_build_and_the_queue_judge_a_notes_original_invoice_alike() {
    use crate::tally::approved_import::{
        ApprovedImportAdmissionError::{
            AdmissionInconsistent, InvoiceReadUnusable, InvoiceRefused,
        },
        QueuedInvoice,
    };
    let catalogue = pilot_catalogue();
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let never = ledger::NumberControl::NoneStanding;
    let august = utf16(super::lab_number_months()[4].3);
    let without_0010 = utf16(super::lab_numbers_august_without_0010());
    let answers = |original: Option<&str>| InvoiceAnswers {
        marks: Some(pilot_marks(16, 223)),
        original_invoice: original.map(str::to_string),
        ..InvoiceAnswers::default()
    };
    let judged = |voucher: &ImportVoucher, original: Option<&str>| {
        InvoiceJudge {
            identity: &identity,
            voucher,
            catalogue: &catalogue,
            control: &never,
        }
        .judge(&answers(original))
    };
    let queued = |voucher: &ImportVoucher, plan: &InvoiceReadPlan, original: Option<&str>| {
        invoice::admit_queued_invoice(
            voucher,
            &identity,
            &catalogue,
            &never,
            &today(),
            &QueuedInvoice {
                plan,
                answers: &answers(original),
            },
        )
    };
    let refused = |code: &str| InvoiceRefused {
        code: code.to_string(),
    };
    let live = pilot_note("BP/26-27/0010", "20260801");
    let cancelled = pilot_note("BP/26-27/0041", "20260820");
    // Asked after the marks; a live original goes on to the listing.
    assert!(matches!(
        judged(&live, None),
        Err(invoice::Verdict::Need(invoice::Need::OriginalInvoice))
    ));
    assert!(matches!(
        judged(&live, Some(&august)),
        Err(invoice::Verdict::Need(invoice::Need::Listing))
    ));
    // A Sales invoice never asks for one.
    assert!(matches!(
        judged(&pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"), None),
        Err(invoice::Verdict::Need(invoice::Need::Listing))
    ));
    let plan = plan_of(&live, &never);
    assert_eq!(
        queued(&live, &plan, Some(&without_0010)),
        Err(refused("note_original_invoice_not_in_book"))
    );
    assert_eq!(
        queued(&cancelled, &plan_of(&cancelled, &never), Some(&august)),
        Err(refused("note_original_invoice_cancelled"))
    );
    // An answer that is not a collection fails, never refuses or passes.
    assert_eq!(
        queued(
            &live,
            &plan,
            Some("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><DATA></DATA></ENVELOPE>")
        ),
        Err(InvoiceReadUnusable {
            code: "invoice_read_collection_absent".to_string()
        })
    );
    // A plan whose original read is missing or another read is a wiring fault.
    let mut other = plan.clone();
    other.original_invoice = None;
    assert_eq!(
        queued(&live, &other, Some(&august)),
        Err(AdmissionInconsistent)
    );
    other.original_invoice = Some(plan.number[4].clone());
    assert_eq!(
        queued(&live, &other, Some(&august)),
        Err(AdmissionInconsistent)
    );
}

/// DERIVED, not Tally's bytes: the pilot lab's captured marks (16 vouchers,
/// 223 masters) with the two counts replaced, each occurring once.
fn pilot_marks(vouchers: u64, masters: u64) -> String {
    pilot_marks_of_book(PILOT, &pilot_lab_guid(), vouchers, masters)
}

/// DERIVED, not Tally's bytes: the pilot lab's captured marks with the company's
/// name and GUID and the two counts replaced, each occurring once. The precheck
/// reads nothing else of the answer.
fn pilot_marks_of_book(name: &str, guid: &str, vouchers: u64, masters: u64) -> String {
    let mut marks = pilot_marks_captured();
    for (from, to) in [
        (
            format!("COMPANY NAME=\"{PILOT}\""),
            format!("COMPANY NAME=\"{name}\""),
        ),
        (pilot_lab_guid(), guid.to_string()),
        (
            "> 16</ALTVCHID>".to_string(),
            format!("> {vouchers}</ALTVCHID>"),
        ),
        (
            "> 223</ALTMSTID>".to_string(),
            format!("> {masters}</ALTMSTID>"),
        ),
    ] {
        assert_eq!(marks.matches(&from).count(), 1, "{from}");
        marks = marks.replace(&from, &to);
    }
    marks
}

/// The captured marks of the invoice round before the post (`m`).
fn pilot_marks_captured() -> String {
    utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-before-post.utf16le.xml"))
}

/// What the queue asks before it sends any read of the invoice (#1337): the
/// currency, then the size limits, on what it has already read. Each outcome is
/// decided here, on the marks and currencies alone, so a refusal needs no read
/// of the plan; a read that cannot be used is told from a refusal by its type.
#[test]
fn the_queue_precheck_judges_the_currency_and_the_limits_before_any_read() {
    use crate::tally::approved_import::{
        ApprovedImportAdmissionError as Refusal, InvoicePrecheckInput,
    };
    let one_currency = utf16(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-currencies.utf16le.xml"
    ));
    let two_currencies = utf16(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_multi_live.utf16le.xml"
    ));
    let guid = pilot_lab_guid();
    let at_lab = |marks: &str, currencies: &str| {
        invoice::queued_precheck(&InvoicePrecheckInput {
            marks,
            currencies,
            company_guid: &guid,
        })
    };
    // Admitted: under the voucher mark, one currency master, and no master mark
    // refuses a book.
    assert_eq!(at_lab(&pilot_marks(16, 223), &one_currency), Ok(()));
    assert_eq!(at_lab(&pilot_marks(16, 900_000), &one_currency), Ok(()));
    // At the voucher mark itself: admitted.
    assert_eq!(at_lab(&pilot_marks(30_000, 223), &one_currency), Ok(()));
    // Over the voucher mark: refused as the build refuses it.
    assert_eq!(
        at_lab(&pilot_marks(30_001, 223), &one_currency),
        Err(Refusal::InvoiceRefused {
            code: "invoice_book_too_many_vouchers".to_string()
        })
    );
    // Two currency masters: the currency's own typed refusal, ahead of the limit.
    assert!(matches!(
        at_lab(&pilot_marks(30_001, 223), &two_currencies),
        Err(Refusal::MultiCurrencyBook { .. })
    ));
    // Marks that cannot be read are a read that could not be used, not a refusal.
    assert!(matches!(
        at_lab("<ENVELOPE/>", &one_currency),
        Err(Refusal::InvoiceReadUnusable { .. })
    ));
}

/// DERIVED, not Tally's bytes: the lab's scoped rates answer with the one `HSNCODE` of `BRIDGE Svc 998313 5%`
/// cut to its first four digits, which draws `hsn_warning_not_six_digits`.
fn pilot_rate_listing_with_a_four_digit_code() -> String {
    let listing = pilot_rate_listing();
    let from = "<HSNCODE TYPE=\"String\">998313</HSNCODE>";
    assert_eq!(listing.matches(from).count(), 1);
    listing.replace(from, "<HSNCODE TYPE=\"String\">9983</HSNCODE>")
}

/// The compliance master answer cut to `legs` (DERIVED, see `rates_cut_to`).
fn pilot_compliance_cut_to(legs: &[&str]) -> String {
    super::rates_cut_to(
        &utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledgers-compliance.utf16le.xml")),
        legs,
    )
}

/// The compliance balance answer cut to `legs` (DERIVED, see `rates_cut_to`).
fn pilot_paired_cut_to(legs: &[&str]) -> String {
    super::rates_cut_to(
        &utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledgers-paired.utf16le.xml")),
        legs,
    )
}

/// The listing the build and the queue read for the pilot invoice: read through
/// the code's own reader over the lab's answers cut to the invoice's ledgers.
async fn pilot_listing() -> crate::tally::runtime::PartyLedgerMasterListing {
    pilot_listing_answering(&[]).await.unwrap()
}

/// As [`pilot_listing`], with some reads answered otherwise.
async fn pilot_listing_answering(
    bodies: &[(char, String)],
) -> anyhow::Result<crate::tally::runtime::PartyLedgerMasterListing> {
    let from = ADMISSION_ORDER.find("ebsbs").unwrap();
    let to = ADMISSION_ORDER.find("eQsQse").unwrap();
    let lab = pilot_lab_over_replacing(&ADMISSION_ORDER[from..to], bodies);
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    lab.server
        .runtime
        .fetch_named_ledger_masters_with_evidence(
            lab.server.tally_config(),
            &lab.identity,
            today(),
            plan_of(&voucher, &ledger::NumberControl::NoneStanding).listing_ledgers,
        )
        .await
}

/// The answers the queue would read for the pilot invoice, `rates` being its
/// scoped rates answer.
async fn pilot_queue_answers(rates: String) -> InvoiceAnswers {
    InvoiceAnswers {
        marks: Some(pilot_marks_captured()),
        listing: Some(pilot_listing().await),
        rates: Some(rates),
        voucher_types: Some(pilot_text(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-voucher-types.utf16le.xml"))),
        // The twelve month answers, August DERIVED without the invoice (as
        // `pilot_plan`'s '5').
        number: super::lab_number_months()
            .iter()
            .enumerate()
            .map(|(index, month)| match index {
                4 => pilot_text(super::lab_numbers_august_without_0010()),
                _ => pilot_text(month.3),
            })
            .collect(),
        registration: Some(pilot_tax_units()),
        company_hsn: Some(pilot_text(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-object.utf16le.xml"))),
        ..InvoiceAnswers::default()
    }
}

fn pilot_text(bytes: &[u8]) -> String {
    utf16(bytes)
}

/// The queue's re-read of an invoice with a recorded HSN/SAC warning
/// (#1337, #691): the warning the build recorded, read again, is admitted; a
/// warning that is gone, one that came, and one that moved are each the master
/// that changed, named `hsn_warnings` (and not a wiring fault or a refusal).
/// The answers are the lab's own except the rates answer, which is derived
/// twice (the parent filter, then one code cut to four digits for the warned
/// case).
#[tokio::test]
async fn the_queue_holds_a_warned_invoice_to_the_warning_the_build_recorded() {
    use crate::tally::approved_import::{
        ApprovedImportAdmissionError::InvoiceMastersChanged, QueuedInvoice,
    };
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let catalogue = pilot_catalogue();
    let control = ledger::NumberControl::NoneStanding;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let plan = plan_of(&voucher, &control);
    let warned = pilot_queue_answers(pilot_rate_listing_with_a_four_digit_code()).await;
    let unwarned = pilot_queue_answers(pilot_rate_listing()).await;
    // What the build records of each.
    let observed_of = |answers: &InvoiceAnswers| {
        InvoiceJudge {
            identity: &identity,
            voucher: &voucher,
            catalogue: &catalogue,
            control: &control,
        }
        .judge(answers)
        .unwrap_or_else(|verdict| panic!("{verdict:?}"))
    };
    let (recorded_warned, recorded_unwarned) = (observed_of(&warned), observed_of(&unwarned));
    assert_eq!(recorded_warned.hsn_warnings.len(), 1);
    assert_eq!(
        recorded_warned.hsn_warnings[0].ledger,
        "BRIDGE Svc 998313 5%"
    );
    assert!(recorded_unwarned.hsn_warnings.is_empty());
    let queue = |recorded: &invoice::InvoiceObserved, answers: &InvoiceAnswers| {
        let mut saved = voucher.clone();
        saved.invoice.as_mut().unwrap().observed = Some(recorded.clone());
        invoice::admit_queued_invoice(
            &saved,
            &identity,
            &catalogue,
            &control,
            &today(),
            &QueuedInvoice {
                plan: &plan,
                answers,
            },
        )
    };
    // The recorded warning, read again: admitted; so is no warning twice.
    assert_eq!(queue(&recorded_warned, &warned), Ok(()));
    assert_eq!(queue(&recorded_unwarned, &unwarned), Ok(()));
    // A warning that is gone, and one that came, are changes.
    let changed = Err(InvoiceMastersChanged {
        field: "hsn_warnings",
    });
    assert_eq!(queue(&recorded_warned, &unwarned), changed);
    assert_eq!(queue(&recorded_unwarned, &warned), changed);
    // A warning that moved (the build recorded another length) is a change too.
    let mut moved = recorded_warned.clone();
    moved.hsn_warnings[0].characters += 1;
    assert_eq!(queue(&moved, &warned), changed);
}

/// Every sales ledger's code is judged, not only the first by name: the
/// second of the pilot invoice's two, `BRIDGE Svc 998314 5%`, cut to four
/// digits is warned about, and with both cut both are, in name order. DERIVED,
/// not Tally's bytes: the scoped rates answer with each named code cut to its
/// first four digits, as `pilot_rate_listing_with_a_four_digit_code`.
#[tokio::test]
async fn every_sales_ledgers_code_is_judged_in_name_order() {
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let catalogue = pilot_catalogue();
    let control = ledger::NumberControl::NoneStanding;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let cut = |listing: String, code: &str| {
        let from = format!("<HSNCODE TYPE=\"String\">{code}</HSNCODE>");
        assert_eq!(listing.matches(&from).count(), 1, "{code}");
        listing.replace(&from, "<HSNCODE TYPE=\"String\">9983</HSNCODE>")
    };
    let judge = InvoiceJudge {
        identity: &identity,
        voucher: &voucher,
        catalogue: &catalogue,
        control: &control,
    };
    let warned_on = |answers: &InvoiceAnswers| {
        judge
            .judge(answers)
            .unwrap_or_else(|verdict| panic!("{verdict:?}"))
            .hsn_warnings
            .into_iter()
            .map(|warning| warning.ledger)
            .collect::<Vec<_>>()
    };
    let second = pilot_queue_answers(cut(pilot_rate_listing(), "998314")).await;
    assert_eq!(warned_on(&second), ["BRIDGE Svc 998314 5%"]);
    let both = pilot_queue_answers(cut(cut(pilot_rate_listing(), "998313"), "998314")).await;
    assert_eq!(
        warned_on(&both),
        ["BRIDGE Svc 998313 5%", "BRIDGE Svc 998314 5%"]
    );
}

/// The range of the one `<tag>` element of `ledger`'s row in `listing`.
fn element_of_ledger(listing: &str, ledger: &str, tag: &str) -> std::ops::Range<usize> {
    let row = format!("<LEDGER NAME=\"{ledger}\"");
    assert_eq!(listing.matches(&row).count(), 1, "{ledger}");
    let start = listing.find(&row).unwrap();
    let end = start + listing[start..].find("</LEDGER>").unwrap();
    let open_tag = format!("<{tag}>");
    let close_tag = format!("</{tag}>");
    assert_eq!(
        listing[start..end].matches(&open_tag).count(),
        1,
        "{ledger}"
    );
    let open = start + listing[start..end].find(&open_tag).unwrap();
    let close = open + listing[open..end].find(&close_tag).unwrap() + close_tag.len();
    open..close
}

/// DERIVED, not Tally's bytes: the scoped rates answer with the one HSN/SAC
/// row of `BRIDGE Svc 998314 5%` replaced by the one row the lab's rates
/// capture (`pilot-lab-ledger-rates-hsn`) gives `BRIDGE Svc INH2 5%`, a sales
/// ledger whose row defers to its group: its date and `As per Company/Group`,
/// with no code.
fn pilot_rate_listing_deferring_998314() -> String {
    let capture = utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-hsn.utf16le.xml"));
    let deferring = &capture[element_of_ledger(&capture, "BRIDGE Svc INH2 5%", "HSNDETAILS.LIST")];
    assert!(deferring.contains(">As per Company/Group<") && !deferring.contains("<HSNCODE"));
    let mut listing = pilot_rate_listing();
    let own = element_of_ledger(&listing, "BRIDGE Svc 998314 5%", "HSNDETAILS.LIST");
    assert!(listing[own.clone()].contains(">998314<"));
    listing.replace_range(own, deferring);
    listing
}

/// A sales ledger whose own HSN/SAC row defers to its group (DERIVED, see
/// `pilot_rate_listing_deferring_998314`) has the build read the groups after
/// the company object, and the invoice is admitted. The groups answer is the
/// lab's capture (`pilot-lab-groups-hsn`, served as `G`), where `Sales
/// Accounts` carries 998342; that the code is taken from the group rather than
/// the company follows from the fixtures and is not asserted here.
#[tokio::test]
async fn a_sales_ledger_deferring_to_its_group_is_admitted() {
    let order = format!("{ADMISSION_ORDER}eGsGse");
    let groups = utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-groups-hsn.utf16le.xml"));
    let lab = pilot_lab_over_replacing(
        &order,
        &[('Q', pilot_rate_listing_deferring_998314()), ('G', groups)],
    );
    let (outcome, _, requests) =
        admit_on(lab, pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales")).await;
    assert_eq!(outcome, Ok(()));
    assert_eq!(requests.len(), order.len());
}

/// The two number reads are built only from an `InvoiceNumber`, so a number its
/// TDL literal cannot hold never becomes a request: the invoice's own number is
/// refused as `invoice_number_invalid`, and a journal control whose number is
/// not one is `invoice_number_control_unreadable`. The codes a caller sees are
/// pinned here.
#[test]
fn a_number_the_literal_cannot_hold_is_refused_before_either_number_read() {
    let catalogue = pilot_catalogue();
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let none = ledger::NumberControl::NoneStanding;
    let mut voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    voucher.voucher_number = Some("A B".to_string());
    let judge = InvoiceJudge {
        identity: &identity,
        voucher: &voucher,
        catalogue: &catalogue,
        control: &none,
    };
    match judge.request(invoice::Need::Number(0)) {
        Err(invoice::Verdict::Refused(refusals)) => {
            assert_eq!(refusals.len(), 1);
            assert_eq!(refusals[0].code.as_str(), "invoice_number_invalid");
        }
        other => panic!("{other:?}"),
    }
    let ledger::NumberControl::Known { batch_id, date, .. } = known_control() else {
        panic!("the fixture control is a known one");
    };
    let control = ledger::NumberControl::Known {
        batch_id,
        number: "A\"B".to_string(),
        date,
        guid: None,
    };
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let judge = InvoiceJudge {
        identity: &identity,
        voucher: &voucher,
        catalogue: &catalogue,
        control: &control,
    };
    match judge.request(invoice::Need::NumberControl) {
        Err(invoice::Verdict::Failed(code)) => {
            assert_eq!(code.as_str(), "invoice_number_control_unreadable");
        }
        other => panic!("{other:?}"),
    }
}

/// The listing's rows are held to the catalogue at every position, by the
/// judge the build and the queue run (#1331, #2058): each of the invoice's
/// ledgers in turn, as the listing read returned it, is lost its GUID, given a
/// foreign one, renamed, padded or recased in its name, or lost, padded,
/// recased or changed in its parent, and each is refused under its own cause;
/// the same GUID in capitals is accepted. DERIVED: the lab's listing with the
/// stated edit to one record, after the code's own reader has read it.
#[tokio::test]
async fn a_listing_row_is_held_to_the_catalogue_at_every_position() {
    use bridge_tally_protocol::PartyLedgerMasterFieldObservation::{NotObserved, Returned};
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let control = ledger::NumberControl::NoneStanding;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let catalogue = pilot_catalogue();
    let judged = |catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
                  answers: &InvoiceAnswers| {
        InvoiceJudge {
            identity: &identity,
            voucher: &voucher,
            catalogue,
            control: &control,
        }
        .judge(answers)
    };
    let count = pilot_listing().await.records.len();
    assert!(count > 1);
    let differs = "ledger_scope_row_differs_from_catalogue";
    type Edit = Box<dyn Fn(&mut crate::tally::runtime::PartyLedgerMasterListing, usize)>;
    let rekey =
        |listing: &mut crate::tally::runtime::PartyLedgerMasterListing, at: usize, to: String| {
            let from = listing.records[at].ledger.name.clone();
            let guid = listing.ledger_guids.remove(&from).unwrap();
            listing.ledger_guids.insert(to.clone(), guid);
            listing.records[at].ledger.name = to;
        };
    let cases: Vec<(&str, Edit, Option<&str>)> = vec![
        (
            "no guid",
            Box::new(|l, at| {
                let name = l.records[at].ledger.name.clone();
                l.ledger_guids.remove(&name);
            }),
            Some("ledger_scope_row_without_guid"),
        ),
        (
            "foreign guid",
            Box::new(|l, at| {
                let name = l.records[at].ledger.name.clone();
                l.ledger_guids
                    .insert(name, format!("{}-0000ffff", pilot_lab_guid()));
            }),
            Some("ledger_scope_row_not_named"),
        ),
        (
            "guid in capitals",
            Box::new(|l, at| {
                let name = l.records[at].ledger.name.clone();
                let guid = l.ledger_guids.get_mut(&name).unwrap();
                *guid = guid.to_ascii_uppercase();
            }),
            None,
        ),
        (
            "name padded",
            Box::new(move |l, at| {
                let to = format!("{} ", l.records[at].ledger.name);
                rekey(l, at, to);
            }),
            Some(differs),
        ),
        (
            "name recased",
            Box::new(move |l, at| {
                let name = l.records[at].ledger.name.clone();
                let upper = name.to_uppercase();
                rekey(
                    l,
                    at,
                    if upper == name {
                        name.to_lowercase()
                    } else {
                        upper
                    },
                );
            }),
            Some(differs),
        ),
        (
            "name lost its end",
            Box::new(move |l, at| {
                let to = l.records[at]
                    .ledger
                    .name
                    .trim_end_matches(char::is_alphanumeric)
                    .to_string();
                let to = if to == l.records[at].ledger.name {
                    format!("{to}x")
                } else {
                    to
                };
                rekey(l, at, to);
            }),
            Some(differs),
        ),
        (
            "parent not returned",
            Box::new(|l, at| l.records[at].ledger.parent = NotObserved),
            Some(differs),
        ),
        (
            "parent padded",
            Box::new(|l, at| {
                let parent = l.records[at]
                    .ledger
                    .parent
                    .returned_text()
                    .unwrap()
                    .to_string();
                l.records[at].ledger.parent = Returned(format!("{parent} "));
            }),
            Some(differs),
        ),
        (
            "parent recased",
            Box::new(|l, at| {
                let parent = l.records[at]
                    .ledger
                    .parent
                    .returned_text()
                    .unwrap()
                    .to_string();
                let upper = parent.to_uppercase();
                l.records[at].ledger.parent = Returned(if upper == parent {
                    parent.to_lowercase()
                } else {
                    upper
                });
            }),
            Some(differs),
        ),
        (
            "parent another",
            Box::new(|l, at| {
                l.records[at].ledger.parent = Returned("BRIDGE Elsewhere".to_string())
            }),
            Some(differs),
        ),
    ];
    for at in 0..count {
        for (label, edit, cause) in &cases {
            let mut answers = pilot_queue_answers(pilot_rate_listing()).await;
            edit(answers.listing.as_mut().unwrap(), at);
            match (judged(&catalogue, &answers), cause) {
                (Ok(_), None) => {}
                (Err(invoice::Verdict::Refused(refusals)), Some(cause)) => {
                    assert_eq!(refusals.len(), 1, "{label} at {at}");
                    assert_eq!(
                        refusals[0].code.as_str(),
                        "invoice_ledger_listing_rows_differ",
                        "{label} at {at}"
                    );
                    assert_eq!(
                        refusals[0].detail,
                        invoice::RefusalDetail::Value((*cause).to_string()),
                        "{label} at {at}"
                    );
                }
                (other, cause) => panic!("{label} at {at}: {other:?}, wanted {cause:?}"),
            }
        }
    }
}

/// A listing row whose parent was not returned is not read as the text a
/// workbook shows for it: a ledger whose catalogue parent is a group called
/// "Not observed" still has no matching row when the listing did not return one.
/// DERIVED: the lab's catalogue with the walk-in customer's `PARENT` replaced,
/// and the lab's listing with that record's parent not returned.
#[tokio::test]
async fn a_parent_the_listing_did_not_return_is_not_a_group_called_not_observed() {
    use bridge_tally_protocol::PartyLedgerMasterFieldObservation::NotObserved;
    let identity = crate::tally::VerifiedCompanyIdentity::test_fixture(PILOT, pilot_lab_guid());
    let control = ledger::NumberControl::NoneStanding;
    let voucher = pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales");
    let catalogue = pilot_catalogue_with_parent(
        "BRIDGE Walk-in",
        bridge_tally_protocol::PartyLedgerMasterFieldObservation::NOT_OBSERVED_WORKBOOK_TEXT,
    );
    let mut answers = pilot_queue_answers(pilot_rate_listing()).await;
    let listing = answers.listing.as_mut().unwrap();
    let at = listing
        .records
        .iter()
        .position(|record| record.ledger.name == "BRIDGE Walk-in")
        .unwrap();
    listing.records[at].ledger.parent = NotObserved;
    match (InvoiceJudge {
        identity: &identity,
        voucher: &voucher,
        catalogue: &catalogue,
        control: &control,
    })
    .judge(&answers)
    {
        Err(invoice::Verdict::Refused(refusals)) => {
            assert_eq!(refusals.len(), 1);
            assert_eq!(
                refusals[0].code.as_str(),
                "invoice_ledger_listing_rows_differ"
            );
            assert_eq!(
                refusals[0].detail,
                invoice::RefusalDetail::Value(
                    "ledger_scope_row_differs_from_catalogue".to_string()
                )
            );
        }
        other => panic!("{other:?}"),
    }
}

#[path = "agent_import_purchase_admission_tests.rs"]
mod purchase_admission_tests;
