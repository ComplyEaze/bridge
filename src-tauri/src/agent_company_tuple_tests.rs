//! Admission rules reuse the desktop boundary and reject altered captured scalars.
use super::*;
use crate::tally::VerifiedCompanyIdentityError;
use tally_protocol_simulator::{
    encode, Fixture, ProductStatus, ScenarioPlan, SequenceSimulator, WireEncoding,
};

const GUID: &str = "61c6de69-1748-461c-ad3f-162cb949df9f";

#[test]
fn company_number_admission_uses_the_existing_ascii_digit_contract() {
    use crate::tally::validators::is_valid_company_number;
    for value in ["0", "1", "000001", "100004", "1234567890123456"] {
        assert!(is_valid_company_number(value), "{value}");
    }
    for value in [
        "",
        " ",
        "abc",
        "12345678901234567",
        "+1",
        "1.0",
        "१२३",
        "1\n",
    ] {
        assert!(!is_valid_company_number(value), "{value:?}");
    }
}

#[tokio::test]
async fn malformed_observed_company_numbers_never_authorize_scoped_reads() {
    let bytes = include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-companies.utf16le.xml");
    let captured = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    for number in ["abc", "12345678901234567", "+1", "1.0", "१२३"] {
        let xml = captured.replace(
            "<COMPANYNUMBER TYPE=\"Number\"> 100004</COMPANYNUMBER>",
            &format!("<COMPANYNUMBER TYPE=\"Number\">{number}</COMPANYNUMBER>"),
        );
        let companies = bridge_tally_protocol::parse_companies_from_collection(&xml).unwrap();
        let selected = companies
            .iter()
            .find(|company| company.guid.as_deref() == Some(GUID))
            .unwrap();
        assert_eq!(
            company_json(selected, &companies)["identity_state"],
            "invalid_company_number"
        );
        assert_eq!(
            VerifiedCompanyIdentity::from_observed_companies(
                selected.name.clone(),
                crate::tally::test_company_guid(GUID),
                selected.company_number.clone().unwrap(),
                selected.books_from.clone().unwrap(),
                &companies,
            )
            .err(),
            Some(VerifiedCompanyIdentityError::InvalidCompanyNumber)
        );
        for (tool, args) in [
            (
                "vouchers",
                json!({"company_guid":GUID,"from":"20260801","to":"20260801"}),
            ),
            (
                "validate_masters",
                json!({"company_guid":GUID,"ledgers":["Cash"]}),
            ),
        ] {
            let plan = ScenarioPlan::new(Fixture::SyntheticXml(xml.clone()))
                .with_encoding(WireEncoding::Utf16Le);
            let response_bytes = encode(&plan.fixture.body(), plan.encoding);
            let status = ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime));
            let simulator =
                SequenceSimulator::spawn(vec![plan.clone(), status.clone(), plan, status]).unwrap();
            let directory = tempfile::tempdir().unwrap();
            let response = identity_tests::server(simulator.address(), directory.path())
                .call_tool(tool, args)
                .await;
            assert_eq!(response["isError"], true);
            let content = &response["structuredContent"];
            assert_eq!(content["result"]["error"]["code"], "company_number_invalid");
            let observed = simulator.finish().unwrap();
            assert_eq!(
                observed.len(),
                4,
                "only the company admission read is allowed"
            );
            assert_eq!(content["evidence"]["state"], "partial");
            assert_eq!(
                content["evidence"]["request_sha256"],
                observed[0].request_body_sha256
            );
            assert_eq!(
                content["evidence"]["response_sha256"],
                sha256_hex(&response_bytes)
            );
            assert_eq!(content["evidence"]["bytes"], 2 * response_bytes.len());
        }
    }
}

/// The company list captured from Tally after a year-end split: both parts of the split company
/// are listed, under one GUID (reference §9.11b).
const AFTER_SPLIT: &str = include_str!(
    "../crates/bridge-tally-protocol/tests/fixtures/company_identity_fields_after_split.utf8.xml"
);
const LATER_PART: &str = "BRIDGE PROBE B SANDBOX - (from 1-Apr-26)";

/// The GUID both parts carry, read from the row of the later part.
fn split_guid() -> String {
    let companies = bridge_tally_protocol::parse_companies_from_collection(AFTER_SPLIT).unwrap();
    let later = companies
        .iter()
        .find(|company| company.name == LATER_PART)
        .unwrap();
    later.guid.clone().unwrap()
}

/// `AFTER_SPLIT` without the row of the part named: the list once the user has closed that part.
fn split_list_without(name: &str) -> String {
    let start = AFTER_SPLIT
        .find(&format!("<COMPANY NAME=\"{name}\""))
        .unwrap();
    let end = start + AFTER_SPLIT[start..].find("</COMPANY>").unwrap() + "</COMPANY>".len();
    format!("{}{}", &AFTER_SPLIT[..start], &AFTER_SPLIT[end..])
}

/// A read of a company split by year, with both parts open, says what to do about it (#2768), and
/// what it tells the reader to look at in `list_companies` is there.
#[tokio::test]
async fn a_read_with_both_parts_of_a_split_company_open_names_the_next_step() {
    let companies = bridge_tally_protocol::parse_companies_from_collection(AFTER_SPLIT).unwrap();
    let split_guid = split_guid();
    let parts = companies
        .iter()
        .filter(|company| company.guid.as_deref() == Some(split_guid.as_str()))
        .map(|company| company_json(company, &companies))
        .map(|row| {
            (
                row["identity_state"].as_str().unwrap().to_string(),
                row["name"].as_str().unwrap().to_string(),
                row["company_number"].as_str().unwrap().to_string(),
            )
        })
        .collect::<Vec<_>>();
    let ambiguous = "ambiguous_duplicate_guid".to_string();
    assert_eq!(
        parts,
        [
            (
                ambiguous.clone(),
                "BRIDGE PROBE B SANDBOX".to_string(),
                "100005".to_string()
            ),
            (ambiguous, LATER_PART.to_string(), "100014".to_string()),
        ]
    );

    for (tool, args) in [
        (
            "vouchers",
            json!({"company_guid":split_guid,"from":"20260801","to":"20260801"}),
        ),
        (
            "validate_masters",
            json!({"company_guid":split_guid,"ledgers":["Cash"]}),
        ),
    ] {
        let list = ScenarioPlan::new(Fixture::SyntheticXml(AFTER_SPLIT.to_string()))
            .with_encoding(WireEncoding::Utf16Le);
        let status = ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime));
        let simulator =
            SequenceSimulator::spawn(vec![list.clone(), status.clone(), list, status]).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let response = identity_tests::server(simulator.address(), directory.path())
            .call_tool(tool, args)
            .await;
        assert_eq!(response["isError"], true, "{tool}");
        let error = &response["structuredContent"]["result"]["error"];
        assert_eq!(error["code"], "company_identity_ambiguous", "{tool}");
        let step = error["remediation"].as_str().expect("a next step");
        for part in [
            "split by year",
            "ambiguous_duplicate_guid",
            "company_number",
            "Ask the user which one they mean, and to close the others with this company_guid in Tally",
            "the company it was prepared for",
            "call list_companies again, and repeat the request only if",
        ] {
            assert!(step.contains(part), "{tool} {part}: {step}");
        }
        assert_eq!(
            simulator.finish().unwrap().len(),
            4,
            "{tool}: only the company admission read is allowed"
        );
    }
}

/// The step works: with either part closed, the same GUID is admitted as the part left open. The
/// list with one part closed is the capture with that row taken out, not a second capture.
#[tokio::test]
async fn closing_either_part_of_a_split_company_admits_the_other() {
    for (closed, left, books_from) in [
        ("BRIDGE PROBE B SANDBOX", LATER_PART, "20260401"),
        (LATER_PART, "BRIDGE PROBE B SANDBOX", "20250401"),
    ] {
        let list = ScenarioPlan::new(Fixture::SyntheticXml(split_list_without(closed)))
            .with_encoding(WireEncoding::Utf16Le);
        let status = ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime));
        let simulator =
            SequenceSimulator::spawn(vec![list.clone(), status.clone(), list, status]).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let (company, _, _) = identity_tests::server(simulator.address(), directory.path())
            .verified_company(&split_guid())
            .await
            .unwrap_or_else(|failure| panic!("{left}: {failure:?}"));
        assert_eq!(company.name, left);
        assert_eq!(company.books_from.as_deref(), Some(books_from));
        simulator.finish().unwrap();
    }
}
