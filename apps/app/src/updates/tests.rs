use super::*;

#[test]
fn a_github_release_is_read() {
    let body = br#"{"tag_name": "v1.6.0", "html_url": "https://github.com/youmssi/donka/releases/tag/v1.6.0",
        "published_at": "2026-10-20T09:00:00Z", "draft": false, "prerelease": false, "assets": []}"#;
    let published = parse(body).unwrap();
    assert_eq!(published.version, "1.6.0");
    assert_eq!(
        published.url,
        "https://github.com/youmssi/donka/releases/tag/v1.6.0"
    );
    assert!(published.published_at.is_some());
    assert!(parse(br#"{"tag_name": "v2.0.0-rc.1", "html_url": "x", "prerelease": true}"#).is_err());
    assert!(parse(b"<html>").is_err());
}

#[test]
fn only_a_later_release_is_newer() {
    assert!(is_newer("1.5.0", "1.6.0"));
    assert!(is_newer("v1.5.0", "1.5.1"));
    assert!(!is_newer("1.6.0", "1.6.0"));
    assert!(!is_newer("1.7.0", "1.6.0"));
    assert!(!is_newer("unknown", "1.6.0"));
    assert!(!is_newer("1.5.0", "latest"));
}

#[test]
fn nothing_is_newer_before_a_check_or_when_checks_are_off() {
    let updates = Updates::new("1.5.0", None);
    assert!(!updates.enabled());
    assert_eq!(updates.newer(), None);
}
