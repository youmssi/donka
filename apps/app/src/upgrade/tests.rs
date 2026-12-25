use super::*;

#[test]
fn env_values_are_read_ignoring_comments() {
    let env = "# Images\nDONKA_VERSION=1.4.0\nDONKA_RUNTIME_VERSION=1.2.0\n# DONKA_REGISTRY=x\n";
    assert_eq!(env_value(env, "DONKA_VERSION").as_deref(), Some("1.4.0"));
    assert_eq!(env_value(env, "DONKA_REGISTRY"), None);
}

#[test]
fn a_new_postgres_major_moves_the_database() {
    let old = "services:\n  postgres:\n    image: postgres:16-alpine\n";
    let change = DatabaseMove::between(old, crate::install::COMPOSE).unwrap();
    assert_eq!(change.from_major, "16");
    assert_eq!(change.to_major, "18");
    assert_eq!(change.to, "postgres:18-alpine");
    let same = "  postgres:\n    image: postgres:18.1\n";
    assert_eq!(DatabaseMove::between(same, crate::install::COMPOSE), None);
    assert_eq!(DatabaseMove::between("no database here", old), None);
    assert_eq!(major_of("postgres:latest"), None);
}

#[test]
fn each_postgres_major_keeps_its_own_volume() {
    assert!(crate::install::COMPOSE.contains("name: donka_postgres_18"));
}

#[test]
fn the_compose_file_names_the_tool_image_the_upgrade_runs() {
    assert!(crate::install::COMPOSE.contains(&format!("image: {COMPOSE_CLI}")));
}

#[test]
fn a_report_reads_as_a_change_record() {
    let mut report = Report {
        started_at: "2026-10-29T10:00:00Z".into(),
        finished_at: "2026-10-29T10:03:00Z".into(),
        from: Versions {
            studio: "1.4.0".into(),
            runtime: "1.2.0".into(),
        },
        to: Versions {
            studio: "1.5.0".into(),
            runtime: "1.2.0".into(),
        },
        outcome: Outcome::RolledBack,
        steps: Vec::new(),
        backup: Some("backups/20261029T100000Z".into()),
    };
    let _ = report.step("back up", Ok("done".into()));
    let _ = report.step("upgrade Studio", Err("Studio did not answer".into()));
    let text = report.text();
    assert!(text.contains("Studio 1.4.0 -> 1.5.0"), "{text}");
    assert!(text.contains("Outcome: RolledBack"), "{text}");
    assert!(
        text.contains("FAIL upgrade Studio: Studio did not answer"),
        "{text}"
    );
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["outcome"], "rolledBack");
    assert_eq!(json["steps"][1]["ok"], false);
}
