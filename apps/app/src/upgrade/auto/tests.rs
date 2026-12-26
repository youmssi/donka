use super::*;
use chrono::NaiveDate;

fn at(date: &str, time: &str) -> NaiveDateTime {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .unwrap()
        .and_time(NaiveTime::parse_from_str(time, "%H:%M").unwrap())
}

#[test]
fn production_never_upgrades_by_itself() {
    assert_eq!(Role::default(), Role::Production);
    assert!(!Role::parse("production").unwrap().upgrades_unattended());
    assert!(Role::parse("staging").unwrap().upgrades_unattended());
    assert!(Role::parse("demo").unwrap().upgrades_unattended());
    assert!(Role::parse("prod").is_err());
}

#[test]
fn a_weekly_window_opens_on_its_day_only() {
    // 2026-11-01 is a Sunday.
    let window = Window::parse("Sun 02:00-04:00").unwrap();
    assert_eq!(window.to_string(), "Sun 02:00-04:00");
    assert_eq!(
        window.opened_at(at("2026-11-01", "02:00")),
        Some(at("2026-11-01", "02:00"))
    );
    assert_eq!(
        window.opened_at(at("2026-11-01", "03:59")),
        Some(at("2026-11-01", "02:00"))
    );
    assert_eq!(window.opened_at(at("2026-11-01", "04:00")), None);
    assert_eq!(window.opened_at(at("2026-11-01", "01:59")), None);
    assert_eq!(window.opened_at(at("2026-11-02", "03:00")), None);
}

#[test]
fn a_window_may_run_past_midnight() {
    let window = Window::parse("Sat 23:00-01:00").unwrap();
    assert_eq!(
        window.opened_at(at("2026-10-31", "23:30")),
        Some(at("2026-10-31", "23:00"))
    );
    assert_eq!(
        window.opened_at(at("2026-11-01", "00:30")),
        Some(at("2026-10-31", "23:00"))
    );
    assert_eq!(window.opened_at(at("2026-11-01", "01:00")), None);
}

#[test]
fn invalid_windows_are_refused() {
    for text in [
        "Funday 02:00-04:00",
        "Sun 2-4",
        "Sun 02:00",
        "02:00-04:00",
        "Sun 02:00-02:00",
    ] {
        assert!(Window::parse(text).is_err(), "{text}");
    }
}

#[test]
fn the_target_is_the_latest_release_of_the_same_major_version() {
    let tags: Vec<String> = [
        "1.4.0",
        "1.5.0",
        "1.5.2",
        "1.6.0-rc.1",
        "2.0.0",
        "latest",
        "sha-abc",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(target("1.4.0", &tags).as_deref(), Some("1.5.2"));
    assert_eq!(target("1.5.2", &tags), None);
    assert_eq!(target("2.0.0", &tags), None);
    assert_eq!(target("edge", &tags), None);
}
