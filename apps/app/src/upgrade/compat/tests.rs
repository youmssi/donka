use super::*;

fn rules(from: &str, runtime: &str) -> Compatibility {
    parse(format!(r#"{{"upgradesFrom": "{from}", "runtime": "{runtime}"}}"#).as_bytes()).unwrap()
}

#[test]
fn the_shipped_file_is_valid() {
    parse(include_bytes!("../../../upgrade.json")).unwrap();
}

#[test]
fn a_release_refuses_versions_its_file_excludes() {
    let rules = rules(">=1.4.0", ">=1.2.0");
    assert_eq!(rules.check("1.4.0", "1.2.0"), Verdict::Compatible);
    assert_eq!(rules.check("v1.5.2", "1.3.0"), Verdict::Compatible);
    assert!(
        matches!(rules.check("1.3.9", "1.2.0"), Verdict::Incompatible(why) if why.contains("intermediate"))
    );
    assert!(
        matches!(rules.check("1.4.0", "1.1.0"), Verdict::Incompatible(why) if why.contains("--runtime-version"))
    );
}

#[test]
fn unreleased_versions_cannot_be_compared() {
    let rules = rules(">=1.0.0", ">=1.0.0");
    assert!(matches!(
        rules.check("edge", "1.0.0"),
        Verdict::Unchecked(_)
    ));
    assert!(matches!(
        rules.check("1.0.0", "sha-abc"),
        Verdict::Unchecked(_)
    ));
}

#[test]
fn unknown_fields_are_refused() {
    assert!(parse(br#"{"upgradesFrom": ">=1", "runtime": ">=1", "from": "x"}"#).is_err());
}
