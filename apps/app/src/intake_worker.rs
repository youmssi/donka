//! Flags the requests from Fieldkit still waiting for a first call past the target delay
//! (DNK-81): each one's owner, or the project's owners when nobody owns it, is emailed once.
//! The notices are queued here and delivered by the email worker.

use donka_decision_log::queue::Recipient;
use donka_decision_log::DecisionLog;
use donka_identity::Identity;
use donka_project::Projects;
use std::time::Duration;

/// A request is noticed within ten minutes of passing the target.
const INTERVAL: Duration = Duration::from_secs(600);

pub async fn run(
    decision_log: DecisionLog,
    projects: Projects,
    identity: Identity,
    public_url: String,
) {
    loop {
        match notify(&decision_log, &projects, &identity, &public_url).await {
            Ok(0) => {}
            Ok(flagged) => tracing::info!(flagged, "intake requests waiting past the target delay"),
            Err(err) => tracing::warn!(%err, "overdue intake requests could not be flagged"),
        }
        tokio::time::sleep(INTERVAL).await;
    }
}

/// One pass: returns how many requests were flagged.
pub async fn notify(
    decision_log: &DecisionLog,
    projects: &Projects,
    identity: &Identity,
    public_url: &str,
) -> Result<usize, String> {
    let overdue = decision_log
        .overdue()
        .await
        .map_err(|err| err.to_string())?;
    let mut flagged = 0;
    for request in &overdue {
        let ids = match request.assignee_id {
            Some(owner) => vec![owner],
            None => projects
                .owner_ids(request.project_id)
                .await
                .map_err(|err| err.to_string())?,
        };
        let users = identity
            .users_by_ids(&ids)
            .await
            .map_err(|err| err.to_string())?;
        let project = projects
            .find(request.project_id)
            .await
            .map_err(|err| err.to_string())?;
        let recipients: Vec<Recipient> = users
            .into_iter()
            .map(|user| Recipient {
                email: user.email,
                language: user.locale.into(),
            })
            .collect();
        let locale = recipients
            .first()
            .map_or("en", |recipient| recipient.language.as_str());
        let link = format!(
            "{}/{locale}/projects/request/?p={}&r={}",
            public_url.trim_end_matches('/'),
            project.key,
            request.id
        );
        decision_log
            .notify_overdue(request, &recipients, &link)
            .await
            .map_err(|err| err.to_string())?;
        flagged += 1;
    }
    Ok(flagged)
}
