use super::*;

#[test]
fn image_references_name_their_registry() {
    let image = ImageRef::parse("ghcr.io/youmssi/donka-studio:1.5.0").unwrap();
    assert_eq!(image.registry, "ghcr.io");
    assert_eq!(image.repository, "youmssi/donka-studio");
    let insecure = vec!["registry.test:5000".to_owned()];
    assert_eq!(
        image.base(&insecure),
        "https://ghcr.io/v2/youmssi/donka-studio"
    );
    let local = ImageRef::parse("registry.test:5000/youmssi/donka-runtime:ci").unwrap();
    assert_eq!(
        local.base(&insecure),
        "http://registry.test:5000/v2/youmssi/donka-runtime"
    );
    assert_eq!(
        local.base(&[]),
        "https://registry.test:5000/v2/youmssi/donka-runtime"
    );
    assert_eq!(
        local.to_string(),
        "registry.test:5000/youmssi/donka-runtime:ci"
    );
    for invalid in [
        "postgres:18-alpine",
        "ghcr.io/youmssi/donka-studio",
        "ghcr.io:x/y",
    ] {
        assert!(ImageRef::parse(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn a_bearer_challenge_is_read() {
    let params = challenge_params(
        r#"Bearer realm="https://ghcr.io/token",service="ghcr.io",scope="repository:youmssi/donka-studio:pull""#,
    )
    .unwrap();
    assert_eq!(params[0], ("realm".into(), "https://ghcr.io/token".into()));
    assert_eq!(params[1], ("service".into(), "ghcr.io".into()));
    assert_eq!(params.len(), 3);
    assert!(challenge_params("Basic realm=\"x\"").is_none());
}
