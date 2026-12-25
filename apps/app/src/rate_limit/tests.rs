use super::*;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

#[test]
fn allows_the_burst_then_refuses_until_a_request_is_restored() {
    let limiter = RateLimiter::per_minute(3);
    let now = Instant::now();
    let client = ip("203.0.113.7");
    for _ in 0..3 {
        assert!(limiter.check_at(client, now).is_ok());
    }
    let wait = limiter.check_at(client, now).unwrap_err();
    assert_eq!(wait, Duration::from_secs(20));
    // Another address has its own budget.
    assert!(limiter.check_at(ip("203.0.113.8"), now).is_ok());
    // One request is restored every 20 seconds.
    assert!(limiter.check_at(client, now + wait).is_ok());
    assert!(limiter.check_at(client, now + wait).is_err());
}

#[test]
fn a_refused_request_does_not_cost_anything() {
    let limiter = RateLimiter::per_minute(1);
    let now = Instant::now();
    let client = ip("203.0.113.7");
    assert!(limiter.check_at(client, now).is_ok());
    for _ in 0..5 {
        assert!(limiter.check_at(client, now).is_err());
    }
    assert!(limiter.check_at(client, now + WINDOW).is_ok());
}

#[test]
fn forwarded_for_is_read_only_from_trusted_proxies() {
    let limits = AuthLimits::new(1, 1, vec!["10.0.0.0/8".parse().unwrap()]);
    let header = Some("198.51.100.9, 203.0.113.7, 10.0.0.2");
    // From the proxy: the last hop that is not a proxy (earlier ones can be forged).
    assert_eq!(limits.client(ip("10.0.0.1"), header), ip("203.0.113.7"));
    // From anyone else: the header is ignored.
    assert_eq!(limits.client(ip("192.0.2.1"), header), ip("192.0.2.1"));
    // From the proxy without the header, or with a malformed one.
    assert_eq!(limits.client(ip("10.0.0.1"), None), ip("10.0.0.1"));
    assert_eq!(
        limits.client(ip("10.0.0.1"), Some("not-an-ip")),
        ip("10.0.0.1")
    );
    // No proxy trusted: never read.
    let none = AuthLimits::new(1, 1, Vec::new());
    assert_eq!(none.client(ip("10.0.0.1"), header), ip("10.0.0.1"));
}
