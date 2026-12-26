use super::*;

#[test]
fn tokens_are_random_prefixed_and_hashed() {
    let a = issue("dnk_log_").unwrap();
    let b = issue("dnk_log_").unwrap();
    assert!(a.token.starts_with("dnk_log_"));
    assert_ne!(a.token, b.token);
    assert_eq!(a.hash, hash(&a.token));
    assert!(a.token.ends_with(&a.hint));
    assert_eq!(a.hint.len(), HINT_CHARS);
}

#[test]
fn the_hash_matches_the_artifact_format_test_vector() {
    assert_eq!(
        hash("dnk_test_token"),
        "d4d813b79f07c455e68458c955824329d902dd5f8e7b0c250fb3f05b3f68c840"
    );
}
