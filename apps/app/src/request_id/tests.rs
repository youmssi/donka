use super::is_safe;

#[test]
fn accepts_common_id_formats() {
    assert!(is_safe("3f1c9a2e-7b1d-4c55-9a0e-1f2b3c4d5e6f"));
    assert!(is_safe("req_01HX.abc"));
}

#[test]
fn rejects_ids_that_could_pollute_logs() {
    assert!(!is_safe(""));
    assert!(!is_safe("a b"));
    assert!(!is_safe("line\nbreak"));
    assert!(!is_safe(&"x".repeat(129)));
}
