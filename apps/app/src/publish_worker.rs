//! Background publishing of the release artifacts queued by deployments, and the record of
//! a scheduled release reaching its instant (DNK-78).

use donka_release::Releases;
use std::time::Duration;

/// Picks up retries that come due and deployments queued by another instance.
const POLL_INTERVAL: Duration = Duration::from_secs(10);

/// Runs until the process stops. A deployment interrupted by shutdown is
/// rolled back and published by the next run.
pub async fn run(releases: Releases) {
    loop {
        if let Err(err) = releases.publish_due().await {
            tracing::warn!(%err, "publishing pass failed");
        }
        // Nothing is switched here: the Runtime does that from the artifact it already holds.
        // This only records that the instant passed, so an environment and its audit say so.
        if let Err(err) = releases.apply_due_schedules().await {
            tracing::warn!(%err, "recording due schedules failed");
        }
        tokio::select! {
            () = releases.deployment_queued() => {}
            () = tokio::time::sleep(POLL_INTERVAL) => {}
        }
    }
}
