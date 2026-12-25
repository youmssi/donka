use super::*;

#[test]
fn limits_are_clamped() {
    assert_eq!(PageRequest::new(None, None).limit, 50);
    assert_eq!(PageRequest::new(Some(0), None).limit, 50);
    assert_eq!(
        PageRequest::new(Some(10), Some(20)),
        PageRequest {
            limit: 10,
            offset: 20
        }
    );
    assert_eq!(PageRequest::new(Some(10_000), None).limit, 100);
}
