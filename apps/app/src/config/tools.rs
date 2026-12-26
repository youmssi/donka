//! Settings that `donka-admin`'s measures read alone, without the rest of Studio's (DNK-113,
//! DNK-121, DNK-124), parsed as [`Config::from_lookup`](super::Config::from_lookup) parses them.

use super::*;

/// What reads documents, alone (`donka-admin reader-eval`, DNK-121): the Docling service's
/// address, key and timeout, and the explanations' endpoint with `DONKA_DOCUMENT_VISION_MODEL` in
/// place of its model, each when configured.
pub struct DocumentReaderSettings {
    pub docling: Option<(String, Option<String>, u64)>,
    pub vision: Option<donka_explain::Settings>,
}

/// Reads [`DocumentReaderSettings`] as `Config::from_lookup` reads them, secret files included.
pub fn document_readers_from_lookup(
    get: impl Fn(&str) -> Option<String>,
) -> Result<DocumentReaderSettings, ConfigError> {
    let files = secret_files(&get)?;
    let get = |key: &str| files.get(key).cloned().or_else(|| get(key));
    let timeout = positive(&get, "DONKA_DOCUMENT_READER_TIMEOUT_SECONDS")?.unwrap_or(300);
    let docling = http_url(&get, "DONKA_DOCUMENT_READER_URL")?.map(|url| {
        let key = get("DONKA_DOCUMENT_READER_API_KEY")
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty());
        (url, key, timeout)
    });
    let model = get("DONKA_DOCUMENT_VISION_MODEL")
        .map(|model| model.trim().to_owned())
        .filter(|model| !model.is_empty());
    let vision = match (model, explain_settings(&get)?) {
        (Some(model), Some(settings)) => Some(donka_explain::Settings { model, ..settings }),
        (Some(_), None) => {
            return Err(invalid(
                "DONKA_DOCUMENT_VISION_MODEL",
                "names a model on the explanations' endpoint: set DONKA_EXPLAIN_URL first",
            ))
        }
        (None, _) => None,
    };
    Ok(DocumentReaderSettings { docling, vision })
}

/// The authoring model alone, without the rest of Studio's settings (`donka-admin
/// authoring-eval`, DNK-113): the explanations' endpoint and key, with `DONKA_AUTHORING_MODEL`
/// in place of its model when set, and `DONKA_AUTHORING_ATTEMPTS`. `None` when no endpoint is
/// configured. Secret files (`X_FILE`) are read as `Config::from_lookup` reads them.
pub fn authoring_model_from_lookup(
    get: impl Fn(&str) -> Option<String>,
) -> Result<Option<(donka_explain::Settings, u32)>, ConfigError> {
    let files = secret_files(&get)?;
    let get = |key: &str| files.get(key).cloned().or_else(|| get(key));
    let attempts = positive(&get, "DONKA_AUTHORING_ATTEMPTS")?.unwrap_or(3);
    let model = get("DONKA_AUTHORING_MODEL")
        .map(|model| model.trim().to_owned())
        .filter(|model| !model.is_empty());
    let Some(mut settings) = explain_settings(&get)? else {
        if model.is_some() {
            return Err(invalid(
                "DONKA_AUTHORING_MODEL",
                "names a model on the explanations' endpoint: set DONKA_EXPLAIN_URL first",
            ));
        }
        return Ok(None);
    };
    if let Some(model) = model {
        settings.model = model;
    }
    Ok(Some((settings, attempts)))
}

/// `DONKA_AUTHORING_DRAFTS` (DNK-123): drafts of each decision, 1 to 3, 1 unless set.
pub fn authoring_drafts(get: &impl Fn(&str) -> Option<String>) -> Result<u32, ConfigError> {
    let var = "DONKA_AUTHORING_DRAFTS";
    match get(var).map(|v| v.trim().parse::<u32>()) {
        None => Ok(1),
        Some(Ok(n)) if (1..=donka_authoring::decisions::MAX_DRAFTS).contains(&n) => Ok(n),
        Some(_) => Err(invalid(var, "must be 1, 2 or 3")),
    }
}

/// `DONKA_OTEL_ENABLED` and `DONKA_MODEL_TRACE_CONTENT` (DNK-124), checked as Studio checks them:
/// each `true` or `false`, off unless set.
pub fn tracing_from_lookup(
    get: impl Fn(&str) -> Option<String>,
) -> Result<(bool, bool), ConfigError> {
    Ok((
        boolean(&get, "DONKA_OTEL_ENABLED", false)?,
        boolean(&get, "DONKA_MODEL_TRACE_CONTENT", false)?,
    ))
}
