use super::*;

#[test]
fn facts_rows_and_tables_are_found_whitespace_and_case_aside() {
    let text = "## Article 1\n\n| Revenu | Montant | Décision |\n| --- | --- | --- |\n| 1\u{a0}500 000 à 3 000 000 | 10 000 000 | Accord |\n";
    assert_eq!(tables(text), 1);
    assert!(has_row(
        text,
        &[
            "1 500 000 à 3 000 000".into(),
            "10 000 000".into(),
            "Accord".into()
        ]
    ));
    assert!(!has_row(text, &["Accord".into(), "10 000 000".into()]));
    // A row flattened into a sentence is not a row.
    assert!(!has_row(
        "1 500 000 à 3 000 000 10 000 000 Accord",
        &["10 000 000".into()]
    ));
    assert!(normal("Entre  21\net 60 ANS").contains(&normal("entre 21 et 60 ans")));
}

#[tokio::test]
async fn studio_alone_reads_the_text_but_not_the_tables_and_refuses_the_scans() {
    let set = built_in();
    assert_eq!(set.len(), 3);
    let result = measure(&Readers::default(), "studio", &set).await;
    let tables = &result.documents[0];
    assert_eq!(tables.read_by.as_deref(), Some("studio"));
    assert!(tables.facts_found >= 6, "{tables:?}");
    // Studio's PDF reading flattens tables: what Docling is for.
    assert_eq!(tables.tables_found, 0);
    assert_eq!(tables.rows_found, 0);
    for scan in &result.documents[1..] {
        assert_eq!(scan.read_by, None, "{scan:?}");
        assert!(scan.error.is_some());
    }
    let table = Report {
        readers: vec![result],
    }
    .table();
    assert!(table.contains("studio   tables/policy.pdf"), "{table}");
}
