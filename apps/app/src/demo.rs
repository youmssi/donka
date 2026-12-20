//! The demo option of an installation (DNK-64, `donka-admin init --demo`).
//!
//! At Studio's first start, on behalf of the first administrator, [`set_up`] imports the
//! retail-credit pack, releases it and deploys the release to staging, where the installed
//! Runtime serves it. Its bureau connector calls the bundled fake bureau, [`bureau`], which
//! `donka-admin demo-bureau` runs. Nothing else differs from a real installation, except on the
//! public demo, where [`admit_visitors`] lets visitors in through one shared account.

use crate::wiring::{write_private, Wired};
use donka_decision_log::DecisionLog;
use donka_identity::{Identity, User};
use donka_pack::{Catalogue, Pack, Packs};
use donka_project::{ProjectError, Projects, Role};
use donka_release::{Bump, Environment, Releases};
use std::path::Path;

/// The pack the demo starts from, and the project key it gets.
pub const PACK: &str = "retail-credit";

/// Imports, releases and deploys the demo project, as the administrator `admin_email`.
/// Returns the project's key.
pub async fn set_up(
    identity: &Identity,
    projects: &Projects,
    packs: &Packs,
    releases: &Releases,
    catalogue: &Catalogue,
    admin_email: &str,
    bureau_url: Option<&str>,
) -> Result<String, String> {
    let admin: User = identity
        .find_by_email(admin_email)
        .await
        .map_err(|err| err.to_string())?
        .filter(|user| user.is_admin)
        .ok_or_else(|| format!("{admin_email} is not an administrator"))?;
    let pack = catalogue
        .get(PACK)
        .map_err(|err| format!("the {PACK} pack is not in the catalogue: {err}"))?;
    let name = pack.manifest.name.get(admin.locale.as_str()).to_owned();
    let pack = match bureau_url {
        Some(url) => with_bureau_at(pack, url),
        None => pack.clone(),
    };
    let imported = packs
        .import(&admin, &pack, PACK, &name)
        .await
        .map_err(|err| err.to_string())?;
    let access = projects
        .access(admin.id, imported.project.id)
        .await
        .map_err(|err| err.to_string())?;
    let release = releases
        .create(&access, Bump::Minor, "Demo: the pack as it ships")
        .await
        .map_err(|err| err.to_string())?;
    releases
        .deploy(&access, Environment::Staging, release.summary.id)
        .await
        .map_err(|err| err.to_string())?;
    Ok(PACK.to_owned())
}

/// Where the pack's connectors expect the fake bureau: a service of the Docker install.
pub const BUREAU_URL: &str = "http://demo-bureau:8080/report";

/// The pack with its connectors calling the fake bureau at `url` instead of [`BUREAU_URL`]: on
/// the public demo, Studio serves the bureau itself (`DONKA_DEMO_BUREAU_KEY`, DNK-105).
fn with_bureau_at(pack: &Pack, url: &str) -> Pack {
    fn point(value: &mut serde_json::Value, url: &str) {
        match value {
            serde_json::Value::Object(map) => {
                if map.get("url").and_then(|v| v.as_str()) == Some(BUREAU_URL) {
                    map.insert("url".to_owned(), url.into());
                }
                map.values_mut().for_each(|v| point(v, url));
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(|v| point(v, url)),
            _ => {}
        }
    }
    let mut pack = pack.clone();
    pack.decisions
        .values_mut()
        .for_each(|graph| point(graph, url));
    pack
}

/// Lets the public demo's visitors in (DNK-105): the shared visitor account, created if needed,
/// is an editor of the demo project, which `admin_email` owns. Run at every start: it changes
/// nothing once done.
pub async fn admit_visitors(
    identity: &Identity,
    projects: &Projects,
    admin_email: &str,
) -> Result<(), String> {
    let admin: User = identity
        .find_by_email(admin_email)
        .await
        .map_err(|err| err.to_string())?
        .filter(|user| user.is_admin)
        .ok_or_else(|| format!("{admin_email} is not an administrator"))?;
    let visitor = identity
        .visitor_account(admin.locale)
        .await
        .map_err(|err| err.to_string())?;
    let access = projects
        .access_by_key(admin.id, PACK)
        .await
        .map_err(|err| format!("the {PACK} project: {err}"))?;
    match projects.add_member(&access, visitor.id, Role::Editor).await {
        Ok(_) | Err(ProjectError::AlreadyMember) => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}

/// The files Fieldkit reads its tokens from, in `DONKA_DEMO_FIELDKIT_DIR` (DNK-108).
pub const FIELDKIT_RUNTIME_TOKEN: &str = "fieldkit-runtime-token";
pub const FIELDKIT_STUDIO_TOKEN: &str = "fieldkit-studio-token";
/// The name both tokens are listed under in Studio.
pub const FIELDKIT_TOKEN_NAME: &str = "Fieldkit (installed)";

/// Wires the demo's Fieldkit (DNK-108): a staging Runtime token for the demo project, which it
/// reads the form's contract and asks for decisions with, and a decision-log token, which it
/// sends requests to the intake route with. Each is issued as the administrator `admin_email`
/// and written to `dir` readable by its owner only, unless its file already holds one. Run at
/// every start of a demo, after [`set_up`]: it changes nothing once done.
pub async fn wire_fieldkit(
    identity: &Identity,
    projects: &Projects,
    releases: &Releases,
    decision_log: &DecisionLog,
    admin_email: &str,
    dir: &Path,
) -> Result<Wired, String> {
    let runtime_file = dir.join(FIELDKIT_RUNTIME_TOKEN);
    let studio_file = dir.join(FIELDKIT_STUDIO_TOKEN);
    let held = |file: &Path| std::fs::read_to_string(file).is_ok_and(|t| !t.trim().is_empty());
    if held(&runtime_file) && held(&studio_file) {
        return Ok(Wired::Already);
    }
    let admin: User = identity
        .find_by_email(admin_email)
        .await
        .map_err(|err| err.to_string())?
        .filter(|user| user.is_admin)
        .ok_or_else(|| format!("{admin_email} is not an administrator"))?;
    if !held(&runtime_file) {
        let access = projects
            .access_by_key(admin.id, PACK)
            .await
            .map_err(|err| format!("the {PACK} project: {err}"))?;
        let issued = releases
            .issue_token(&access, Environment::Staging, FIELDKIT_TOKEN_NAME)
            .await
            .map_err(|err| err.to_string())?;
        write_private(&runtime_file, &issued.token)
            .map_err(|err| format!("cannot write {}: {err}", runtime_file.display()))?;
    }
    if !held(&studio_file) {
        let issued = decision_log
            .issue_token(&admin, Environment::Staging, FIELDKIT_TOKEN_NAME)
            .await
            .map_err(|err| err.to_string())?;
        write_private(&studio_file, &issued.token)
            .map_err(|err| format!("cannot write {}: {err}", studio_file.display()))?;
    }
    Ok(Wired::Issued)
}

/// The fake credit bureau the demo's connector calls. Answers are synthetic and depend only on
/// the last digit of the national identifier: most applicants are clean, `7` and `8` have
/// arrears, `9` serious ones. A request without the key the Runtime holds is refused.
pub mod bureau {
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde_json::{json, Value};
    use std::sync::Arc;

    pub fn router(key: String) -> Router {
        Router::new()
            .route("/health", get(|| async { "ok" }))
            .route("/report", post(report))
            .with_state(Arc::new(key))
    }

    async fn report(
        State(key): State<Arc<String>>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
        let sent = headers.get("x-api-key").and_then(|v| v.to_str().ok());
        if sent != Some(key.as_str()) {
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "unknown key" })),
            ));
        }
        let id = body.get("nationalId").and_then(Value::as_str).unwrap_or("");
        Ok(Json(answer(id)))
    }

    /// The report for a national identifier.
    pub fn answer(national_id: &str) -> Value {
        let (active_loans, worst_days_past_due) = match national_id.chars().last() {
            Some('9') => (3, 120),
            Some('7' | '8') => (2, 45),
            _ => (1, 0),
        };
        json!({
            "checked": true,
            "activeLoans": active_loans,
            "worstDaysPastDue": worst_days_past_due,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::bureau;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use serde_json::json;
    use tower::ServiceExt as _;

    #[test]
    fn answers_depend_on_the_last_digit() {
        assert_eq!(bureau::answer("CM-100")["worstDaysPastDue"], 0);
        assert_eq!(bureau::answer("CM-107")["worstDaysPastDue"], 45);
        assert_eq!(bureau::answer("CM-109")["worstDaysPastDue"], 120);
        assert_eq!(bureau::answer("")["checked"], true);
    }

    #[tokio::test]
    async fn the_bureau_refuses_a_request_without_its_key() {
        let call = |key: Option<&str>| {
            let mut req = Request::post("/report").header("content-type", "application/json");
            if let Some(key) = key {
                req = req.header("x-api-key", key);
            }
            bureau::router("secret".into()).oneshot(
                req.body(Body::from(json!({ "nationalId": "CM-109" }).to_string()))
                    .unwrap(),
            )
        };
        assert_eq!(call(None).await.unwrap().status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            call(Some("other")).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let ok = call(Some("secret")).await.unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
        let body = axum::body::to_bytes(ok.into_body(), 1024).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body, bureau::answer("CM-109"));
    }
}
