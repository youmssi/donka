use super::local_sign_in_allowed;

#[test]
fn local_password_sign_in_is_closed_by_default_when_oidc_is_configured() {
    assert!(local_sign_in_allowed(false, &[], "owner@example.test"));
    assert!(!local_sign_in_allowed(true, &[], "owner@example.test"));
    let allowlist = vec!["owner@example.test".to_owned()];
    assert!(local_sign_in_allowed(
        true,
        &allowlist,
        " OWNER@example.test "
    ));
    assert!(!local_sign_in_allowed(
        true,
        &allowlist,
        "other@example.test"
    ));
}
