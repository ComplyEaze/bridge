use super::*;
use crate::agent::refusal_remediation;

fn recorded() -> ImportCompanyTuple {
    serde_json::from_value(serde_json::json!({
        "name": "Book A", "guid": "g-1", "company_number": "100004", "books_from": "20260401"
    }))
    .unwrap()
}

/// Every combination of the four fields is named exactly, in one order, and an
/// unchanged company is not refused.
#[test]
fn each_changed_field_is_named_alone_and_together() {
    for changed in 0_u8..16 {
        let mut current = recorded();
        let mut expected = Vec::new();
        if changed & 1 != 0 {
            current.name = "Book B".into();
            expected.push(CompanyField::Name);
        }
        if changed & 2 != 0 {
            current.guid = "g-2".into();
            expected.push(CompanyField::Guid);
        }
        if changed & 4 != 0 {
            current.company_number = "100005".into();
            expected.push(CompanyField::CompanyNumber);
        }
        if changed & 8 != 0 {
            current.books_from = serde_json::from_value(serde_json::json!("20270401")).unwrap();
            expected.push(CompanyField::BooksFrom);
        }
        let outcome = refuse_changed_company(Some(&recorded()), &current, false);
        if expected.is_empty() {
            assert!(outcome.is_ok());
            continue;
        }
        let failure = outcome.err().unwrap();
        assert_eq!(failure.code, "company_identity_mismatch");
        assert_eq!(failure.cause, Some(UNSENT_BATCH_COMPANY_CHANGED));
        assert_eq!(failure.read_detail.unwrap().company_differs, expected);
    }
}

/// A batch with an attempt on record is never told to build again, and one
/// without is never told its vouchers are absent.
#[test]
fn the_step_follows_whether_the_batch_may_have_been_sent() {
    let mut current = recorded();
    current.company_number = "100005".into();
    let cause = |dispatched| {
        refuse_changed_company(Some(&recorded()), &current, dispatched)
            .err()
            .unwrap()
            .cause
            .unwrap()
    };
    assert_eq!(cause(true), SENT_BATCH_COMPANY_CHANGED);
    assert_eq!(cause(false), UNSENT_BATCH_COMPANY_CHANGED);
    let sent = refusal_remediation(SENT_BATCH_COMPANY_CHANGED).unwrap();
    assert!(sent.contains("do not build it again"), "{sent}");
    assert!(!sent.contains("build a new batch"), "{sent}");
    assert!(
        sent.contains("verify_import with this same batch_id"),
        "{sent}"
    );
    let unsent = refusal_remediation(UNSENT_BATCH_COMPANY_CHANGED).unwrap();
    assert!(
        unsent.contains("a person may have imported its file"),
        "{unsent}"
    );
    assert!(
        unsent.contains("not there, and only then build a new batch"),
        "{unsent}"
    );
}

/// A batch saved without its company's details names no field, sent or not.
#[test]
fn a_batch_without_a_recorded_company_has_its_own_cause() {
    for dispatched in [false, true] {
        let failure = refuse_changed_company(None, &recorded(), dispatched)
            .err()
            .unwrap();
        assert_eq!(failure.code, "company_identity_mismatch");
        assert_eq!(failure.cause, Some(BATCH_COMPANY_NOT_RECORDED));
        assert!(failure.read_detail.is_none());
    }
    let step = refusal_remediation(BATCH_COMPANY_NOT_RECORDED).unwrap();
    assert!(step.contains("Do not build it again: "), "{step}");
}
