#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use chrono::{NaiveDate, TimeZone, Utc};
use donka_licence::SigningKeyPair;
use donka_shared::clock::ManualClock;

/// A licence file signed with a test key, valid from `from` to `until` (days from today).
fn licence(keys: &SigningKeyPair, today: NaiveDate, from: i64, until: i64) -> String {
    keys.issue(&Licence {
        id: uuid::Uuid::new_v4(),
        customer: "Bank of Tests".to_owned(),
        issued_at: Utc::now(),
        valid_from: today + chrono::Duration::days(from),
        valid_until: today + chrono::Duration::days(until),
        modules: BTreeSet::from([Module::Analysis]),
    })
    .unwrap()
}

fn file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("donka-licence-{}-{name}.json", std::process::id()))
}

fn licensing(path: &std::path::Path, keys: &SigningKeyPair, today: NaiveDate) -> Licensing {
    let start = Utc.from_utc_datetime(&today.and_hms_opt(12, 0, 0).unwrap());
    Licensing::new(
        Some(path.to_owned()),
        None,
        keys.public_key(),
        Arc::new(ManualClock::new(start)),
    )
}

#[test]
fn a_file_that_cannot_be_read_is_refused_and_studio_stays_readable() {
    let keys = SigningKeyPair::from_seed([7; 32]);
    let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    let licensing = licensing(&file("missing"), &keys, today);
    assert_eq!(status_name(&licensing.status()), "refused");
    assert!(licensing.require_changes().is_err());
}

#[test]
fn each_day_of_a_licence_reads_as_its_status() {
    let keys = SigningKeyPair::from_seed([7; 32]);
    let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    let path = file("days");
    for (from, until, expected) in [
        (3, 30, "notYetValid"),
        (-30, -1, "expired"),
        (-30, 5, "active"),
        (-30, 300, "active"),
    ] {
        std::fs::write(&path, licence(&keys, today, from, until)).unwrap();
        let licensing = licensing(&path, &keys, today);
        assert_eq!(
            status_name(&licensing.status()),
            expected,
            "{from}..{until}"
        );
    }
    let _ = std::fs::remove_file(&path);
}

#[cfg(unix)]
#[tokio::test]
async fn a_hangup_reads_the_file_again() {
    let keys = SigningKeyPair::from_seed([7; 32]);
    let today = Utc::now().date_naive();
    let path = file("hangup");
    std::fs::write(&path, licence(&keys, today, -30, -1)).unwrap();
    let licensing = Licensing::new(
        Some(path.clone()),
        None,
        keys.public_key(),
        Arc::new(donka_shared::clock::SystemClock),
    );
    assert_eq!(status_name(&licensing.status()), "expired");

    // Listening here too installs the process's SIGHUP handler before any signal is sent, so a
    // signal that arrives before the watcher listens cannot end the test process.
    let _listening =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).unwrap();
    let watching = tokio::spawn(watch(licensing.clone()));
    std::fs::write(&path, licence(&keys, today, -30, 300)).unwrap();
    // The watcher sets up its SIGHUP handler as it starts; ask until it has read the new file.
    let mut reloaded = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let sent = std::process::Command::new("kill")
            .args(["-HUP", &std::process::id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        tokio::time::sleep(Duration::from_millis(100)).await;
        if status_name(&licensing.status()) == "active" {
            reloaded = true;
            break;
        }
    }
    watching.abort();
    let _ = std::fs::remove_file(&path);
    assert!(reloaded, "the licence was not read again on SIGHUP");
}
