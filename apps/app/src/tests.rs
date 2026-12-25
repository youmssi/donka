use super::{content_security_policy, hsts_value, inline_scripts};

#[test]
fn hsts_is_sent_only_for_an_https_public_url() {
    assert_eq!(
        hsts_value("https://studio.bank.example"),
        Some("max-age=63072000; includeSubDomains")
    );
    assert_eq!(hsts_value("http://localhost:8080"), None);
}

#[test]
fn only_inline_scripts_are_listed_by_hash() {
    let html =
        b"<script src=\"/app.js\"></script><script>first</script><script id=\"x\">second</script>";
    let scripts = inline_scripts(html);
    assert_eq!(scripts, vec![b"first".as_slice(), b"second".as_slice()]);
    // Without an export the base policy is sent unchanged.
    assert_eq!(
        content_security_policy(None),
        super::CONTENT_SECURITY_POLICY
    );
}
