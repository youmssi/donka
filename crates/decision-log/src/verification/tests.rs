use super::*;

fn item(key: &str, required: bool, expires: bool) -> ChecklistItem {
    ChecklistItem {
        key: key.to_owned(),
        label: format!("The {key}"),
        required,
        expires,
    }
}

#[test]
fn numbers_further_than_the_gap_allowed_exceed_it() {
    let declared = json!({ "applicant": { "monthlyIncome": 450000, "age": 38, "name": "Ada" },
                           "loan": { "amount": 2500000 } });
    let verified = json!({ "applicant": { "monthlyIncome": 380000, "age": 38, "name": "Ada B." },
                           "loan": { "amount": 2600000 }, "extra": 1 });
    let found = gaps(&declared, &verified, 10);
    let paths: Vec<&str> = found.iter().map(|gap| gap.path.as_str()).collect();
    assert_eq!(
        paths,
        ["applicant.monthlyIncome", "applicant.name", "loan.amount"]
    );
    assert_eq!(found[0].percent, Some(15.6));
    assert!(found[0].exceeds, "15.6 % is more than 10 %");
    assert_eq!(found[1].percent, None);
    assert!(found[1].exceeds, "another value counts as a gap");
    assert_eq!(found[2].percent, Some(4.0));
    assert!(!found[2].exceeds, "4 % stays within 10 %");
}

#[test]
fn a_field_left_unverified_is_no_gap() {
    let declared = json!({ "a": 1, "b": { "c": 2 } });
    assert!(gaps(&declared, &json!({ "a": 1 }), 0).is_empty());
    let zero = gaps(&json!({ "debt": 0 }), &json!({ "debt": 5 }), 1000);
    assert!(
        zero[0].exceeds && zero[0].percent.is_none(),
        "from zero, any amount exceeds"
    );
}

#[test]
fn required_documents_count_until_received_and_valid() {
    let checklist = [
        item("id", true, true),
        item("payslip", true, false),
        item("extra", false, false),
    ];
    let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    let docs = |id_on: Option<NaiveDate>, payslip: bool| {
        vec![
            DocumentCheck {
                key: "id".into(),
                received: true,
                expires_on: id_on,
            },
            DocumentCheck {
                key: "payslip".into(),
                received: payslip,
                expires_on: None,
            },
        ]
    };
    assert_eq!(missing_documents(&checklist, &[], today), ["id", "payslip"]);
    assert!(missing_documents(&checklist, &docs(Some(today), true), today).is_empty());
    let yesterday = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
    assert_eq!(
        missing_documents(&checklist, &docs(Some(yesterday), true), today),
        ["id"]
    );
    assert_eq!(
        missing_documents(&checklist, &docs(None, true), today),
        ["id"],
        "no expiry date given"
    );
    assert_eq!(
        missing_documents(&checklist, &docs(Some(today), false), today),
        ["payslip"]
    );
}

#[test]
fn a_lookup_finds_the_customer_when_it_answers_fields() {
    let found = lookup_fields(&json!({ "applicant": { "monthlyIncome": 1 } }));
    assert!(found.found);
    let none = lookup_fields(&json!({ "found": false }));
    assert!(!none.found);
    assert_eq!(none.fields, json!({}));
    let flagged = lookup_fields(&json!({ "found": false, "applicant": {} }));
    assert!(!flagged.found, "the decision's own flag wins");
    assert!(!lookup_fields(&Value::Null).found);
}

#[test]
fn a_screening_matches_only_on_hit_true() {
    assert!(screening_hit(&json!({ "hit": true, "list": "sanctions" })));
    assert!(!screening_hit(&json!({ "hit": false })));
    assert!(!screening_hit(&json!({ "hit": "yes" })));
    assert!(!screening_hit(&json!({})));
}

#[test]
fn settings_are_checked() {
    let mut settings = VerificationSettings::defaults("credit-application");
    settings.checklist = vec![item("id", true, true)];
    assert!(check_settings(&settings).is_ok());
    let mut twice = settings.clone();
    twice.checklist.push(item("id", false, false));
    assert!(check_settings(&twice).is_err());
    let mut gap = settings.clone();
    gap.gap_percent = 1001;
    assert!(check_settings(&gap).is_err());
    let mut lookup = settings.clone();
    lookup.lookup_decision = Some("a?b".into());
    assert!(check_settings(&lookup).is_err());
    let mut many = settings;
    many.checklist = (0..=MAX_CHECKLIST_ITEMS)
        .map(|i| item(&format!("d{i}"), false, false))
        .collect();
    assert!(check_settings(&many).is_err());
}

#[test]
fn runtime_addresses_drop_trailing_slashes_and_blanks() {
    let addresses = RuntimeAddresses::new(Some("http://runtime:8080/ ".into()), Some(" ".into()));
    assert_eq!(
        addresses.get(Environment::Staging),
        Some("http://runtime:8080")
    );
    assert_eq!(addresses.get(Environment::Production), None);
    assert_eq!(
        addresses.configured().collect::<Vec<_>>(),
        [Environment::Staging]
    );
}

#[test]
fn the_sheet_is_a_pdf_in_either_language() {
    let mut settings = VerificationSettings::defaults("credit-application");
    settings.checklist = vec![item("id", true, true)];
    settings.second_person = true;
    let payload = IntakePayload {
        answers: json!({ "applicant": { "monthlyIncome": 450000 } }),
        result: Some(json!({ "decision": "approve" })),
        consent: None,
        agent: None,
        callback: None,
        verification: Some(VerificationRecord {
            verified: Some(json!({ "applicant": { "monthlyIncome": 380000 } })),
            result: Some(json!({ "decision": "review", "reasons": ["income"] })),
            release_id: Some("release-1".into()),
            screening: Some(json!({ "hit": false })),
            gaps: gaps(
                &json!({ "applicant": { "monthlyIncome": 450000 } }),
                &json!({ "applicant": { "monthlyIncome": 380000 } }),
                10,
            ),
            documents: vec![DocumentCheck {
                key: "id".into(),
                received: true,
                expires_on: NaiveDate::from_ymd_opt(2030, 1, 1),
            }],
            override_reason: Some("Salary confirmed by the employer".into()),
            ..Default::default()
        }),
    };
    for locale in [Locale::En, Locale::Fr] {
        let sheet = Sheet {
            reference: "REF-1",
            decision_key: "credit-application",
            request_release: Uuid::nil(),
            received_at: Utc::now(),
            state: Some("pending_confirmation"),
            override_outcome: Some("favourable"),
            verified_by: "officer@bank.test".into(),
            verified_at: Some(Utc::now()),
            override_by: "officer@bank.test".into(),
            confirmed_by: None,
            settings: &settings,
            payload: &payload,
            today: Utc::now(),
            locale,
        };
        let bytes = sheet.render().unwrap();
        assert!(bytes.starts_with(b"%PDF"));
    }
}
