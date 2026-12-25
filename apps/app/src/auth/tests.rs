use super::*;

#[test]
fn finds_the_session_cookie_among_others() {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::COOKIE,
        HeaderValue::from_static("theme=dark; donka_session=abc_123; lang=fr"),
    );
    assert_eq!(session_token(&headers), Some("abc_123"));
}

#[test]
fn empty_or_missing_cookie_is_no_session() {
    let mut headers = HeaderMap::new();
    assert_eq!(session_token(&headers), None);
    headers.insert(header::COOKIE, HeaderValue::from_static("donka_session="));
    assert_eq!(session_token(&headers), None);
}

#[test]
fn cookie_attributes() {
    let settings = CookieSettings {
        secure: true,
        max_age_seconds: 60,
    };
    assert_eq!(
        settings.session("tok").to_str().unwrap(),
        "donka_session=tok; Path=/; HttpOnly; SameSite=Lax; Max-Age=60; Secure"
    );
    assert!(settings.clear().to_str().unwrap().contains("Max-Age=0"));
}
