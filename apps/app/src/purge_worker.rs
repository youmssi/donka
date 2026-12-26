//! Background purge of decision records older than the retention period, and the monthly
//! partitions the coming records go to (DNK-68), and of call-back numbers past their delay
//! (DNK-80).

use donka_analysis::Analysis;
use donka_decision_log::DecisionLog;
use std::time::Duration;

/// Records go within an hour of reaching the end of their retention period.
const INTERVAL: Duration = Duration::from_secs(3600);

/// Runs until the process stops. Each pass makes sure the coming months have their partition,
/// then purges, audited per project it purged.
pub async fn run(decision_log: DecisionLog, analysis: Analysis) {
    loop {
        if let Err(err) = decision_log.ensure_partitions().await {
            tracing::warn!(%err, "decision log partitions could not be created ahead");
        }
        // Runs naming records past retention go first, so none points at a record that is gone.
        match analysis.forget_purged_records().await {
            Ok(0) => {}
            Ok(removed) => tracing::info!(removed, "analysis runs on purged records removed"),
            Err(err) => {
                tracing::warn!(%err, "analysis runs on purged records could not be removed")
            }
        }
        match decision_log.purge().await {
            Ok(0) => {}
            Ok(purged) => tracing::info!(purged, "decision records past retention purged"),
            Err(err) => tracing::warn!(%err, "decision log purge failed"),
        }
        // Call-back numbers left on intake requests no file was opened on (DNK-80).
        match decision_log.erase_callbacks().await {
            Ok(0) => {}
            Ok(erased) => tracing::info!(erased, "call-back numbers past their delay erased"),
            Err(err) => tracing::warn!(%err, "call-back numbers could not be erased"),
        }
        tokio::time::sleep(INTERVAL).await;
    }
}
