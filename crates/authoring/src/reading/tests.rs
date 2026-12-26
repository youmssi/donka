#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use crate::proposal::tests::{credit, model};
use crate::split::Section;

fn source(index: u32, heading: &str, text: &str) -> Source {
    Source {
        document: "policy.md".into(),
        section: Section {
            index,
            heading: Some(heading.into()),
            page: None,
            text: text.into(),
        },
    }
}

fn data(name: &str, kind: &str) -> DataUse {
    DataUse {
        name: name.into(),
        kind: kind.into(),
        unit: None,
        values: Vec::new(),
        description: String::new(),
    }
}

#[test]
fn a_long_section_is_read_in_parts_and_a_short_one_whole() {
    assert_eq!(
        parts("Article 1\nThe applicant is 21.\n"),
        vec!["Article 1\nThe applicant is 21.\n"]
    );
    let long = "A line of a long manual.\n".repeat(1500);
    let split = parts(&long);
    assert!(split.len() >= 3, "{}", split.len());
    assert!(split.iter().all(|p| p.len() <= MAX_PART_CHARS));
    assert_eq!(split.concat(), long);
    // A single line longer than a part is cut, at a character boundary.
    let line = "é".repeat(MAX_PART_CHARS);
    let split = parts(&line);
    assert_eq!(split.concat(), line);
    assert!(split.iter().all(|p| p.len() <= MAX_PART_CHARS));
}

#[test]
fn the_data_of_every_section_merge_by_name_case_and_separators_aside() {
    let mut age = data("applicant.age", "integer");
    age.unit = Some("years".into());
    age.description = "The applicant's age".into();
    let mut status = data("applicant.employment", "string");
    status.values = vec!["salaried".into(), "self-employed".into()];
    let mut status_again = data("Applicant.Employment", "string");
    status_again.values = vec!["self-employed".into(), "retired".into()];
    let sections = vec![
        SectionRead {
            reference: "policy.md#2".into(),
            heading: None,
            rules: Vec::new(),
            data: vec![age, status],
            skipped: false,
            error: None,
        },
        SectionRead {
            reference: "policy.md#3".into(),
            heading: None,
            rules: Vec::new(),
            data: vec![
                status_again,
                data("applicant_age", "number"),
                data("2bad", "number"),
                data("loan.amount", "money"),
            ],
            skipped: false,
            error: None,
        },
    ];
    let merged = merge(&sections);
    let names: Vec<&str> = merged.iter().map(|f| f.name.as_str()).collect();
    // `applicant_age` is `applicant.age` with another separator; `2bad` is no field name.
    assert_eq!(
        names,
        ["applicant.age", "applicant.employment", "loan.amount"]
    );
    let employment = &merged[1];
    assert_eq!(employment.values, ["salaried", "self-employed", "retired"]);
    assert_eq!(employment.sections, ["policy.md#2", "policy.md#3"]);
    assert_eq!(merged[0].unit.as_deref(), Some("years"));
    // An unknown type is read as text, for the editor to correct.
    assert_eq!(merged[2].kind, "string");
    assert_eq!(merged[0].sections, ["policy.md#2", "policy.md#3"]);
}

#[test]
fn the_confirmed_fields_become_a_nested_contract() {
    let fields = vec![
        DataField {
            name: "applicant.age".into(),
            kind: "integer".into(),
            unit: Some("years".into()),
            values: Vec::new(),
            description: "Age".into(),
            sections: vec!["policy.md#2".into()],
        },
        DataField {
            name: "applicant.employment".into(),
            kind: "string".into(),
            unit: None,
            values: vec!["salaried".into(), "self-employed".into()],
            description: "Employment".into(),
            sections: Vec::new(),
        },
        DataField {
            name: "loan.start".into(),
            kind: "date".into(),
            unit: None,
            values: Vec::new(),
            description: String::new(),
            sections: Vec::new(),
        },
    ];
    check_fields(&fields).unwrap();
    let contract = contract(&fields);
    assert_eq!(contract["required"], json!(["applicant", "loan"]));
    let applicant = &contract["properties"]["applicant"];
    assert_eq!(applicant["required"], json!(["age", "employment"]));
    assert_eq!(applicant["properties"]["age"]["type"], "integer");
    assert_eq!(applicant["properties"]["age"]["description"], "Age (years)");
    assert_eq!(
        applicant["properties"]["employment"]["enum"],
        json!(["salaried", "self-employed"])
    );
    assert_eq!(
        contract["properties"]["loan"]["properties"]["start"]["format"],
        "date"
    );
    let agreed = Agreed {
        contract,
        rules: Vec::new(),
    };
    assert_eq!(
        agreed.fields(),
        ["applicant.age", "applicant.employment", "loan.start"]
    );

    let mut twice = fields.clone();
    twice.push(DataField {
        name: "Applicant.Age".into(),
        ..fields[0].clone()
    });
    assert_eq!(
        check_fields(&twice),
        Err(FieldsError::Duplicate("Applicant.Age".into()))
    );
    let mut clash = fields.clone();
    clash.push(DataField {
        name: "applicant".into(),
        ..fields[0].clone()
    });
    assert_eq!(
        check_fields(&clash),
        Err(FieldsError::Clash("applicant.age".into()))
    );
    let mut typed = fields.clone();
    typed[0].kind = "money".into();
    assert_eq!(
        check_fields(&typed),
        Err(FieldsError::Type("applicant.age".into()))
    );
    assert_eq!(check_fields(&[]), Err(FieldsError::Count));
}

#[tokio::test]
async fn each_section_is_read_alone_with_the_data_found_so_far() {
    let (client, seen) = model(&[
        r#"{"rules":[{"condition":"the applicant is under 21","action":"decline"}],"data":[{"name":"applicant.age","type":"integer","unit":"years","description":"Age"}]}"#,
        r#"{"rules":[],"data":[]}"#,
    ])
    .await;
    let sources = vec![
        source(1, "Title", "Credit"),
        source(
            2,
            "Article 1 - Age",
            "The applicant is 21 or older; younger applicants are declined.",
        ),
        source(
            3,
            "Article 2 - Contacts",
            "Write to the credit desk for any question about this policy.",
        ),
    ];
    let mut heard = Vec::new();
    let reading = read(&client, &sources, &mut |p| heard.push(p))
        .await
        .unwrap();
    // The title is too short to hold a rule: it is not sent.
    assert!(reading.sections[0].skipped);
    assert_eq!(reading.calls, 2);
    assert_eq!(reading.sections[1].rules[0].source, "policy.md#2");
    assert_eq!(reading.sections[1].rules[0].action, "decline");
    assert!(reading.sections[2].rules.is_empty());
    assert_eq!(reading.data.len(), 1);
    assert_eq!(reading.data[0].sections, ["policy.md#2"]);
    assert_eq!(reading.tokens.input, 2000);
    assert_eq!(heard.len(), 3);
    assert_eq!(heard[2].read, 3);
    assert_eq!(heard[2].total, 3);
    // The second section is told the data the first one named.
    let sent = seen.lock().unwrap();
    let second = sent[1]["messages"][1]["content"].as_str().unwrap();
    assert!(
        second.contains("- applicant.age (integer): Age"),
        "{second}"
    );
    assert!(
        second.contains("Section [policy.md#3] Article 2 - Contacts"),
        "{second}"
    );
}

#[tokio::test]
async fn the_credit_policy_is_read_section_by_section() {
    let (_, sources) = credit();
    let (client, _) = model(&[r#"{"rules":[],"data":[]}"#]).await;
    let reading = read(&client, &sources, &mut |_| {}).await.unwrap();
    assert_eq!(reading.sections.len(), sources.len());
    assert!(reading.calls >= 1);
}
