use donka_identity::Locale;
use donka_licence::Module;
use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::PathBuf;

/// Settings read from the environment at startup (documented in `.env.example`).
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub listen: SocketAddr,
    pub engine_workers: Option<usize>,
    /// Versioned prefix every endpoint lives under, e.g. `/api/v1`.
    pub api_base_path: String,
    /// PostgreSQL connection string. Contains credentials: never log it.
    pub database_url: String,
    /// Apply pending migrations at startup.
    pub db_migrate: bool,
    pub db_max_connections: u32,
    /// Where people reach Studio, used to build links (e.g. password setup).
    pub public_url: String,
    /// Send the session cookie only over HTTPS. Turn off only for local HTTP.
    pub cookie_secure: bool,
    /// The address Studio's and the Runtime's ports are published on, on an
    /// installation `donka-admin init` prepared (`DONKA_PUBLISH_ADDRESS`,
    /// DNK-86); `donka-admin doctor` warns when it reaches beyond this server
    /// over plain HTTP. Unset outside such an installation.
    pub publish_address: Option<std::net::IpAddr>,
    /// Export traces and request metrics over OTLP (`DONKA_OTEL_ENABLED`); off by default.
    pub otel_enabled: bool,
    /// Put the prompts and answers on the model calls' spans (`DONKA_MODEL_TRACE_CONTENT`,
    /// DNK-124): they quote the documents and decisions, so off by default.
    pub model_trace_content: bool,
    /// Readable log lines instead of one JSON object per line (`DONKA_LOG_FORMAT=text`,
    /// DNK-116); JSON unless set.
    pub readable_logs: bool,
    /// The installation's other services `donka-admin doctor` checks (DNK-116), by their Compose
    /// names unless `DONKA_DOCTOR_SERVICES` lists them (`runtime=http://…,fieldkit=http://…`).
    pub doctor_services: Vec<(&'static str, String)>,
    pub session_idle_minutes: u32,
    pub sign_in_max_failures: u32,
    pub sign_in_lock_minutes: u32,
    /// Sign-in attempts per minute from one client address (DNK-32).
    pub sign_in_rate_limit: u32,
    /// Password-reset requests per minute from one client address.
    pub password_reset_rate_limit: u32,
    /// Reverse proxies whose `X-Forwarded-For` names the client (addresses or CIDR ranges).
    pub trusted_proxies: Vec<ipnet::IpNet>,
    /// On an empty database, create this administrator and print a setup link.
    pub bootstrap_admin_email: Option<String>,
    /// Language of the first administrator (others choose theirs when invited).
    pub default_locale: Locale,
    pub invitation_link_hours: u32,
    pub password_reset_link_minutes: u32,
    /// SMTP server, e.g. `smtp://user:pass@host:587?tls=required`. Contains
    /// credentials: never log it.
    pub smtp_url: String,
    /// Sender of account emails, e.g. `Donka <donka@bank.example>`.
    pub smtp_from: String,
    /// Failed sends after which an account email is abandoned.
    pub email_max_attempts: u32,
    /// Static export of the web app to serve on the same origin; API only when unset.
    pub web_dir: Option<PathBuf>,
    /// Where release artifacts are written: `s3://bucket[/prefix]` (S3, MinIO)
    /// or `file:///path` (a folder, e.g. on a single server).
    pub storage_url: String,
    /// Settings of an S3 store as `object_store` names them (`aws_endpoint`,
    /// `aws_region`, keys…). The secret key is a credential: never log them.
    pub storage_options: Vec<(String, String)>,
    /// Failed writes after which a deployment is given up (it can be retried by hand).
    pub publish_max_attempts: u32,
    /// Base64 of the 32-byte key decision records are encrypted with. A secret:
    /// never log it, and keep it safe (records cannot be read without it).
    pub decision_log_key: String,
    /// Keys records were sealed with before a rotation (DNK-40): they open those
    /// records until `donka-app decision-log reseal` re-seals them, and never
    /// seal. Secrets, like the current key.
    pub decision_log_previous_keys: Vec<String>,
    /// Base64 of the 32-byte key the identifiers people are found by are hashed
    /// with (DNK-75). A secret; changing it means indexing the log again.
    pub person_index_key: String,
    /// Base64 of the 32-byte key second-step secrets are sealed with (DNK-59). A
    /// secret: without it, nobody with a second step can sign in.
    pub second_step_key: String,
    /// Keys second-step secrets were sealed with before a rotation: they still
    /// open them, and each secret is re-sealed with the current key at its next use.
    pub second_step_previous_keys: Vec<String>,
    /// Who must use a second sign-in step (`DONKA_MFA_REQUIRED`).
    pub mfa_required: MfaRequired,
    /// Decision records older than this are purged.
    pub decision_log_retention_days: u32,
    /// A call-back number left on an intake request is erased after this many days unless a
    /// file is opened on the request (`DONKA_INTAKE_CALLBACK_DAYS`, DNK-80).
    pub intake_callback_days: u32,
    /// Hours a request from Fieldkit may wait for its first call before its owner is told
    /// (`DONKA_INTAKE_CONTACT_HOURS`, DNK-81).
    pub intake_contact_hours: u32,
    /// Where the staging and production Runtimes answer Studio, for verification at the branch
    /// (`DONKA_RUNTIME_URL_STAGING`, `DONKA_RUNTIME_URL_PRODUCTION`, DNK-82). Unset: requests
    /// cannot be verified in that environment.
    pub runtime_url_staging: Option<String>,
    pub runtime_url_production: Option<String>,
    /// Whether production decision impact analysis is available.
    pub analysis_enabled: bool,
    /// Maximum decision-log records one analysis may read (`DONKA_ANALYSIS_MAX_RECORDS`).
    pub analysis_max_records: usize,
    /// A shift index below this reads as a stable population
    /// (`DONKA_STABILITY_STABLE_BELOW`, DNK-57).
    pub stability_stable_below: f64,
    /// A shift index at or above this reads as a population that moved
    /// (`DONKA_STABILITY_SHIFTED_AT`).
    pub stability_shifted_at: f64,
    /// Bins holding fewer records than this are hidden, so a bin cannot point at one person
    /// (`DONKA_STABILITY_MINIMUM_BIN`).
    pub stability_minimum_bin: u64,
    /// Whether a measure crossing into breach emails the project's owners
    /// (`DONKA_STABILITY_ALERTS`). Off unless set, so no installation starts sending mail when
    /// it upgrades.
    pub stability_alerts: bool,
    /// The customer's LLM endpoint that explains logged decisions; `None`
    /// (the default) turns explanations off. Holds a key: never log it.
    pub explain: Option<donka_explain::Settings>,
    /// Another model on the explanations' endpoint for authoring (`DONKA_AUTHORING_MODEL`,
    /// DNK-109); the explanations' model when `None`.
    pub authoring_model: Option<String>,
    /// How many times authoring asks the model for a proposal that passes the checks
    /// (`DONKA_AUTHORING_ATTEMPTS`, ADR-013).
    pub authoring_attempts: u32,
    /// How many drafts of each decision a plan makes, keeping the one that passes the most
    /// scenarios (`DONKA_AUTHORING_DRAFTS`, DNK-123): 1 unless set, at most 3. Each draft is
    /// another set of calls to the model, so more only where the model's owner agrees.
    pub authoring_drafts: u32,
    /// The largest document the library takes (`DONKA_DOCUMENT_MAX_BYTES`, DNK-110): 10 MB
    /// unless set, at most 15 MB (requests are capped at 16 MB).
    pub document_max_bytes: usize,
    /// A Docling service that reads scans, pictures and tables (`DONKA_DOCUMENT_READER_URL`,
    /// DNK-121); Studio reads documents itself when it is unset or does not answer.
    pub document_reader_url: Option<String>,
    /// Its `X-Api-Key` (`DONKA_DOCUMENT_READER_API_KEY` or its `_FILE`). A secret.
    pub document_reader_api_key: Option<String>,
    /// How long a document reader is waited for (`DONKA_DOCUMENT_READER_TIMEOUT_SECONDS`): 300
    /// unless set.
    pub document_reader_timeout_seconds: u64,
    /// A vision model on the explanations' endpoint that reads scanned pages and pictures
    /// (`DONKA_DOCUMENT_VISION_MODEL`, DNK-121).
    pub document_vision_model: Option<String>,
    /// Folder of the packs offered when a project is created (DNK-43), one folder per
    /// pack; none are offered when unset. Projects can still be made from a pack file.
    pub packs_dir: Option<PathBuf>,
    /// The licence file Donka issued for this installation (DNK-77). Unset: evaluation, where
    /// everything works but nothing reaches production.
    pub licence_file: Option<PathBuf>,
    /// The optional modules the installation turns on (`DONKA_MODULES`, DNK-74), within what the
    /// licence includes; every module the licence includes when unset.
    pub modules: Option<BTreeSet<Module>>,
    /// Where the installation's Runtime lets connectors call, as `donka-admin init` writes it
    /// for both (DNK-84): `DONKA_CONNECTOR_ALLOWED_HOSTS` and `DONKA_CONNECTOR_HOSTS`
    /// (`NAME=host,host;OTHER=host`). Unset: Studio does not know, and does not warn.
    pub connector_destinations: Option<ConnectorHosts>,
    /// Where Studio writes, at first start, the decision-log token of the staging Runtime it
    /// is installed with (DNK-64). Unset: Runtimes get their token from an administrator.
    pub runtime_log_token_file: Option<PathBuf>,
    /// The installation's artifact signing key (DNK-87), `keyId=<base64 seed>`
    /// in `DONKA_ARTIFACT_SIGNING_KEY` (or its `_FILE`): Studio signs every
    /// artifact it publishes, and the Runtime checks it against the matching
    /// public key. A secret: never log it. Unset: artifacts stay unsigned.
    pub artifact_signing: Option<donka_release::artifact::Signing>,
    /// Set by `donka-admin init --demo` (DNK-64): at the first start, the retail-credit pack is
    /// imported, released and deployed to staging as the first administrator.
    pub demo: bool,
    /// The public demo (DNK-105, `DONKA_DEMO_VISITORS`, needs `DONKA_DEMO`): the sign-in page
    /// offers **Try the demo**, which signs a visitor into one shared account, a member of the
    /// demo project who is not an administrator. Off by default.
    pub demo_visitors: bool,
    /// The installation runs on a free hosting plan that sleeps when idle (DNK-105,
    /// `DONKA_FREE_PLAN`): the sign-in page says it may need a minute to wake up. Off by
    /// default, so an installation on a customer's own servers never says so.
    pub free_plan: bool,
    /// The public demo (DNK-105, `DONKA_DEMO_BUREAU_KEY`, needs `DONKA_DEMO`): Studio serves the
    /// fake credit bureau at `/demo-bureau`, to callers that send this key, and the demo
    /// project's connector calls it there. A secret. Unset: the bureau runs as its own service.
    pub demo_bureau_key: Option<String>,
    /// The demo on one machine (DNK-108, `DONKA_DEMO_FIELDKIT_DIR`, needs `DONKA_DEMO`): Studio
    /// writes, in this folder, the two tokens Fieldkit sends the demo project's requests with
    /// (one for the staging Runtime, one for the intake route), so nobody copies them by hand.
    pub demo_fieldkit_dir: Option<PathBuf>,
    /// The release feed Studio checks once a day for a newer Donka (DNK-64); `None` with
    /// `DONKA_UPDATE_CHECK=false`, for installations without internet access.
    pub update_check_url: Option<String>,
    /// Optional organisation OpenID Connect provider (DNK-60).
    pub oidc: Option<OidcSettings>,
    /// When set, only these accounts may use local password sign-in (break-glass access).
    pub local_sign_in_allowlist: Vec<String>,
}

#[derive(Clone, PartialEq)]
pub struct OidcSettings {
    pub issuer_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub scopes: Vec<String>,
    pub group_claim: String,
    pub administrator_group: Option<String>,
}

impl std::fmt::Debug for OidcSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcSettings")
            .field("issuer_url", &self.issuer_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &"[redacted]")
            .field("scopes", &self.scopes)
            .field("group_claim", &self.group_claim)
            .field("administrator_group", &self.administrator_group)
            .finish()
    }
}

/// Who must sign in with a second step (DNK-59). Anyone may turn one on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MfaRequired {
    None,
    /// Instance administrators and anyone owning a project.
    Privileged,
    All,
}

/// Settings that hold a secret, each with the setting naming a file that holds it instead
/// (`X_FILE`): Docker and Kubernetes secrets, and vault agents, deliver secrets as files.
pub const SECRET_SETTINGS: [(&str, &str); 14] = [
    ("DATABASE_URL", "DATABASE_URL_FILE"),
    ("DONKA_SMTP_URL", "DONKA_SMTP_URL_FILE"),
    (
        "DONKA_STORAGE_ACCESS_KEY_ID",
        "DONKA_STORAGE_ACCESS_KEY_ID_FILE",
    ),
    (
        "DONKA_STORAGE_SECRET_ACCESS_KEY",
        "DONKA_STORAGE_SECRET_ACCESS_KEY_FILE",
    ),
    ("DONKA_DECISION_LOG_KEY", "DONKA_DECISION_LOG_KEY_FILE"),
    (
        "DONKA_DECISION_LOG_PREVIOUS_KEYS",
        "DONKA_DECISION_LOG_PREVIOUS_KEYS_FILE",
    ),
    ("DONKA_PERSON_INDEX_KEY", "DONKA_PERSON_INDEX_KEY_FILE"),
    ("DONKA_SECOND_STEP_KEY", "DONKA_SECOND_STEP_KEY_FILE"),
    ("DONKA_OIDC_CLIENT_SECRET", "DONKA_OIDC_CLIENT_SECRET_FILE"),
    (
        "DONKA_SECOND_STEP_PREVIOUS_KEYS",
        "DONKA_SECOND_STEP_PREVIOUS_KEYS_FILE",
    ),
    ("DONKA_EXPLAIN_API_KEY", "DONKA_EXPLAIN_API_KEY_FILE"),
    (
        "DONKA_DOCUMENT_READER_API_KEY",
        "DONKA_DOCUMENT_READER_API_KEY_FILE",
    ),
    ("DONKA_DEMO_BUREAU_KEY", "DONKA_DEMO_BUREAU_KEY_FILE"),
    (
        "DONKA_ARTIFACT_SIGNING_KEY",
        "DONKA_ARTIFACT_SIGNING_KEY_FILE",
    ),
];

/// The web app calls the API here (apps/web `API_BASE`).
const WEB_API_BASE_PATH: &str = "/api/v1";

#[derive(Debug, thiserror::Error, PartialEq)]
#[error("{var} {reason}")]
pub struct ConfigError {
    pub var: &'static str,
    pub reason: String,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads settings through `get` so tests do not touch the process environment. A secret
    /// setting given as a file (`X_FILE`) is read first, as if it were `X`.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let files = secret_files(&get)?;
        let get = |key: &str| files.get(key).cloned().or_else(|| get(key));
        let listen = get("DONKA_LISTEN")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .map_err(|_| invalid("DONKA_LISTEN", "must be host:port, e.g. 0.0.0.0:8080"))?;

        let api_base_path = get("DONKA_API_BASE_PATH").unwrap_or_else(|| "/api/v1".into());
        validate_base_path(&api_base_path)?;

        let database_url = required(
            &get,
            "DATABASE_URL",
            "is required, e.g. postgres://user:pass@host:5432/donka",
        )?;
        let smtp_url = required(
            &get,
            "DONKA_SMTP_URL",
            "is required, e.g. smtp://user:pass@mail.bank.example:587?tls=required",
        )?;
        let smtp_from = required(
            &get,
            "DONKA_SMTP_FROM",
            "is required, e.g. Donka <donka@bank.example>",
        )?;
        let default_locale = match get("DONKA_DEFAULT_LOCALE") {
            None => Locale::En,
            Some(value) => value
                .parse()
                .map_err(|reason: String| invalid("DONKA_DEFAULT_LOCALE", &reason))?,
        };

        let public_url = get("DONKA_PUBLIC_URL").unwrap_or_else(|| "http://localhost:8080".into());
        if !(public_url.starts_with("http://") || public_url.starts_with("https://"))
            || public_url.ends_with('/')
        {
            return Err(invalid(
                "DONKA_PUBLIC_URL",
                "must start with http:// or https:// and not end with '/'",
            ));
        }

        let web_dir = get("DONKA_WEB_DIR")
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from);
        if web_dir.is_some() && api_base_path != WEB_API_BASE_PATH {
            return Err(invalid(
                "DONKA_API_BASE_PATH",
                "must stay /api/v1 when DONKA_WEB_DIR is set: the web app calls /api/v1",
            ));
        }

        let storage_url = required(
            &get,
            "DONKA_STORAGE_URL",
            "is required, e.g. s3://donka-releases or file:///var/lib/donka/releases",
        )?;
        if !(storage_url.starts_with("s3://") || storage_url.starts_with("file:///")) {
            return Err(invalid(
                "DONKA_STORAGE_URL",
                "must start with s3:// (S3, MinIO) or file:/// (a folder)",
            ));
        }
        let mut storage_options = Vec::new();
        for (var, option) in [
            ("DONKA_STORAGE_ENDPOINT", "aws_endpoint"),
            ("DONKA_STORAGE_REGION", "aws_region"),
            ("DONKA_STORAGE_ACCESS_KEY_ID", "aws_access_key_id"),
            ("DONKA_STORAGE_SECRET_ACCESS_KEY", "aws_secret_access_key"),
        ] {
            if let Some(value) = get(var).filter(|v| !v.trim().is_empty()) {
                if option == "aws_endpoint" && value.starts_with("http://") {
                    // A local MinIO usually listens on plain HTTP.
                    storage_options.push(("aws_allow_http".to_owned(), "true".to_owned()));
                }
                storage_options.push((option.to_owned(), value));
            }
        }

        let decision_log_key = required(
            &get,
            "DONKA_DECISION_LOG_KEY",
            "is required: 32 random bytes in base64 (e.g. `openssl rand -base64 32`)",
        )?;
        donka_shared::cipher::Cipher::from_base64(&decision_log_key)
            .map_err(|err| invalid("DONKA_DECISION_LOG_KEY", &err.to_string()))?;
        let decision_log_previous_keys = previous_keys(&get, "DONKA_DECISION_LOG_PREVIOUS_KEYS")?;
        let person_index_key = required(
            &get,
            "DONKA_PERSON_INDEX_KEY",
            "is required: 32 random bytes in base64 (e.g. `openssl rand -base64 32`)",
        )?;
        donka_decision_log::PersonKey::from_base64(&person_index_key)
            .map_err(|err| invalid("DONKA_PERSON_INDEX_KEY", &err.to_string()))?;

        let second_step_key = required(
            &get,
            "DONKA_SECOND_STEP_KEY",
            "is required: 32 random bytes in base64 (e.g. `openssl rand -base64 32`)",
        )?;
        donka_shared::cipher::Cipher::from_base64(&second_step_key)
            .map_err(|err| invalid("DONKA_SECOND_STEP_KEY", &err.to_string()))?;
        let second_step_previous_keys = previous_keys(&get, "DONKA_SECOND_STEP_PREVIOUS_KEYS")?;
        let mfa_required = match get("DONKA_MFA_REQUIRED").as_deref().map(str::trim) {
            None | Some("") | Some("none") => MfaRequired::None,
            Some("privileged") => MfaRequired::Privileged,
            Some("all") => MfaRequired::All,
            Some(_) => {
                return Err(invalid(
                    "DONKA_MFA_REQUIRED",
                    "must be none, privileged or all",
                ))
            }
        };

        let explain = explain_settings(&get)?;
        let authoring_model = get("DONKA_AUTHORING_MODEL")
            .map(|model| model.trim().to_owned())
            .filter(|model| !model.is_empty());
        if authoring_model.is_some() && explain.is_none() {
            return Err(invalid(
                "DONKA_AUTHORING_MODEL",
                "names a model on the explanations' endpoint: set DONKA_EXPLAIN_URL first",
            ));
        }
        let document_vision_model = get("DONKA_DOCUMENT_VISION_MODEL")
            .map(|model| model.trim().to_owned())
            .filter(|model| !model.is_empty());
        if document_vision_model.is_some() && explain.is_none() {
            return Err(invalid(
                "DONKA_DOCUMENT_VISION_MODEL",
                "names a model on the explanations' endpoint: set DONKA_EXPLAIN_URL first",
            ));
        }
        let oidc = oidc_settings(&get)?;
        let demo = boolean(&get, "DONKA_DEMO", false)?;
        let demo_visitors = boolean(&get, "DONKA_DEMO_VISITORS", false)?;
        if demo_visitors && !demo {
            return Err(invalid(
                "DONKA_DEMO_VISITORS",
                "needs DONKA_DEMO=true: visitors join the demo project",
            ));
        }
        let demo_bureau_key = get("DONKA_DEMO_BUREAU_KEY").filter(|v| !v.trim().is_empty());
        if demo_bureau_key.is_some() && !demo {
            return Err(invalid(
                "DONKA_DEMO_BUREAU_KEY",
                "needs DONKA_DEMO=true: the bureau answers the demo project",
            ));
        }
        let demo_fieldkit_dir = get("DONKA_DEMO_FIELDKIT_DIR")
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from);
        if demo_fieldkit_dir.is_some() && !demo {
            return Err(invalid(
                "DONKA_DEMO_FIELDKIT_DIR",
                "needs DONKA_DEMO=true: the tokens give Fieldkit the demo project",
            ));
        }
        let local_sign_in_allowlist = get("DONKA_LOCAL_SIGN_IN_ALLOWLIST")
            .unwrap_or_default()
            .split(',')
            .map(|email| email.trim().to_ascii_lowercase())
            .filter(|email| !email.is_empty())
            .collect();

        Ok(Self {
            listen,
            engine_workers: positive(&get, "DONKA_ENGINE_WORKERS")?,
            api_base_path,
            database_url,
            db_migrate: boolean(&get, "DONKA_DB_MIGRATE", true)?,
            db_max_connections: positive(&get, "DONKA_DB_MAX_CONNECTIONS")?.unwrap_or(10),
            public_url,
            cookie_secure: boolean(&get, "DONKA_COOKIE_SECURE", true)?,
            publish_address: publish_address(&get)?,
            otel_enabled: boolean(&get, "DONKA_OTEL_ENABLED", false)?,
            model_trace_content: boolean(&get, "DONKA_MODEL_TRACE_CONTENT", false)?,
            readable_logs: readable_logs(&get)?,
            doctor_services: doctor_services(&get)?,
            session_idle_minutes: positive(&get, "DONKA_SESSION_IDLE_MINUTES")?.unwrap_or(480),
            sign_in_max_failures: positive(&get, "DONKA_SIGN_IN_MAX_FAILURES")?.unwrap_or(5),
            sign_in_lock_minutes: positive(&get, "DONKA_SIGN_IN_LOCK_MINUTES")?.unwrap_or(15),
            sign_in_rate_limit: positive(&get, "DONKA_SIGN_IN_RATE_LIMIT")?.unwrap_or(10),
            password_reset_rate_limit: positive(&get, "DONKA_PASSWORD_RESET_RATE_LIMIT")?
                .unwrap_or(5),
            trusted_proxies: trusted_proxies(&get)?,
            bootstrap_admin_email: get("DONKA_BOOTSTRAP_ADMIN_EMAIL")
                .filter(|v| !v.trim().is_empty()),
            default_locale,
            invitation_link_hours: positive(&get, "DONKA_INVITATION_LINK_HOURS")?.unwrap_or(72),
            password_reset_link_minutes: positive(&get, "DONKA_PASSWORD_RESET_LINK_MINUTES")?
                .unwrap_or(30),
            smtp_url,
            smtp_from,
            email_max_attempts: positive(&get, "DONKA_EMAIL_MAX_ATTEMPTS")?.unwrap_or(10),
            web_dir,
            storage_url,
            storage_options,
            publish_max_attempts: positive(&get, "DONKA_PUBLISH_MAX_ATTEMPTS")?.unwrap_or(10),
            decision_log_key,
            decision_log_previous_keys,
            person_index_key,
            second_step_key,
            second_step_previous_keys,
            mfa_required,
            // Five years, a common minimum for credit files.
            decision_log_retention_days: positive(&get, "DONKA_DECISION_LOG_RETENTION_DAYS")?
                .unwrap_or(1825),
            intake_callback_days: positive(&get, "DONKA_INTAKE_CALLBACK_DAYS")?.unwrap_or(30),
            intake_contact_hours: positive(&get, "DONKA_INTAKE_CONTACT_HOURS")?.unwrap_or(24),
            runtime_url_staging: http_url(&get, "DONKA_RUNTIME_URL_STAGING")?,
            runtime_url_production: http_url(&get, "DONKA_RUNTIME_URL_PRODUCTION")?,
            analysis_enabled: boolean(&get, "DONKA_ANALYSIS_ENABLED", true)?,
            analysis_max_records: positive(&get, "DONKA_ANALYSIS_MAX_RECORDS")?.unwrap_or(10_000)
                as usize,
            // 0.1 and 0.25 are the thresholds risk teams publish for a shift index.
            stability_stable_below: positive(&get, "DONKA_STABILITY_STABLE_BELOW")?.unwrap_or(0.1),
            stability_shifted_at: stability_shifted_at(&get)?,
            // Five is the usual smallest cell in disclosure control. Raise it where the
            // population is small enough that five still identifies someone.
            stability_minimum_bin: positive(&get, "DONKA_STABILITY_MINIMUM_BIN")?.unwrap_or(5),
            stability_alerts: boolean(&get, "DONKA_STABILITY_ALERTS", false)?,
            explain,
            authoring_model,
            authoring_attempts: positive(&get, "DONKA_AUTHORING_ATTEMPTS")?.unwrap_or(3),
            authoring_drafts: authoring_drafts(&get)?,
            document_max_bytes: document_max_bytes(&get)?,
            document_reader_url: http_url(&get, "DONKA_DOCUMENT_READER_URL")?,
            document_reader_api_key: get("DONKA_DOCUMENT_READER_API_KEY")
                .map(|key| key.trim().to_owned())
                .filter(|key| !key.is_empty()),
            document_reader_timeout_seconds: positive(
                &get,
                "DONKA_DOCUMENT_READER_TIMEOUT_SECONDS",
            )?
            .unwrap_or(300),
            document_vision_model,
            packs_dir: get("DONKA_PACKS_DIR")
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from),
            licence_file: get("DONKA_LICENCE_FILE")
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from),
            modules: modules(&get)?,
            connector_destinations: connector_destinations(&get)?,
            artifact_signing: artifact_signing(&get)?,
            runtime_log_token_file: get("DONKA_RUNTIME_LOG_TOKEN_FILE")
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from),
            demo,
            demo_visitors,
            free_plan: boolean(&get, "DONKA_FREE_PLAN", false)?,
            demo_bureau_key,
            demo_fieldkit_dir,
            update_check_url: if boolean(&get, "DONKA_UPDATE_CHECK", true)? {
                Some(
                    get("DONKA_UPDATE_CHECK_URL")
                        .filter(|v| !v.trim().is_empty())
                        .unwrap_or_else(|| crate::updates::DEFAULT_URL.to_owned()),
                )
            } else {
                None
            },
            oidc,
            local_sign_in_allowlist,
        })
    }
}

fn oidc_settings(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Option<OidcSettings>, ConfigError> {
    let issuer = get("DONKA_OIDC_ISSUER").filter(|value| !value.trim().is_empty());
    let client_id = get("DONKA_OIDC_CLIENT_ID").filter(|value| !value.trim().is_empty());
    let client_secret = get("DONKA_OIDC_CLIENT_SECRET").filter(|value| !value.trim().is_empty());
    if issuer.is_none() && client_id.is_none() && client_secret.is_none() {
        return Ok(None);
    }
    let issuer_url = issuer
        .ok_or_else(|| invalid("DONKA_OIDC_ISSUER", "is required when OIDC is configured"))?;
    let client_id = client_id.ok_or_else(|| {
        invalid(
            "DONKA_OIDC_CLIENT_ID",
            "is required when OIDC is configured",
        )
    })?;
    let client_secret = client_secret.ok_or_else(|| {
        invalid(
            "DONKA_OIDC_CLIENT_SECRET",
            "is required when OIDC is configured",
        )
    })?;
    let parsed = reqwest::Url::parse(&issuer_url)
        .map_err(|_| invalid("DONKA_OIDC_ISSUER", "must be a valid HTTPS issuer URL"))?;
    let allow_http = boolean(get, "DONKA_OIDC_ALLOW_HTTP", false)?;
    if parsed.scheme() != "https" && parsed.host_str() != Some("localhost") && !allow_http {
        return Err(invalid(
            "DONKA_OIDC_ISSUER",
            "must use HTTPS (HTTP is allowed for localhost or explicit development configuration)",
        ));
    }
    let scopes = get("DONKA_OIDC_SCOPES")
        .unwrap_or_else(|| "openid,profile,email".to_owned())
        .split(',')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(Some(OidcSettings {
        issuer_url,
        client_id,
        client_secret,
        scopes,
        group_claim: get("DONKA_OIDC_GROUP_CLAIM")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "groups".to_owned()),
        administrator_group: get("DONKA_OIDC_ADMIN_GROUP").filter(|value| !value.trim().is_empty()),
    }))
}

/// `DONKA_ARTIFACT_SIGNING_KEY`: `keyId=<base64 of the 32-byte Ed25519 seed>`
/// (DNK-87); unset, artifacts are published unsigned.
fn artifact_signing(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Option<donka_release::artifact::Signing>, ConfigError> {
    use base64::Engine as _;
    let Some(value) = get("DONKA_ARTIFACT_SIGNING_KEY").filter(|v| !v.trim().is_empty()) else {
        return Ok(None);
    };
    let invalid_key = || {
        invalid(
            "DONKA_ARTIFACT_SIGNING_KEY",
            "must name its key, e.g. DONKA_ARTIFACT_SIGNING_KEY=2026-01=<base64 seed>",
        )
    };
    let (key_id, encoded) = value.split_once('=').ok_or_else(invalid_key)?;
    let seed: [u8; 32] = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(encoded.trim())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(invalid_key)?;
    Ok(Some(donka_release::artifact::Signing {
        key_id: key_id.trim().to_owned(),
        seed,
    }))
}

/// Keys used before a rotation, separated by commas, spaces or new lines; each
/// must be a valid key.
fn previous_keys(
    get: &impl Fn(&str) -> Option<String>,
    var: &'static str,
) -> Result<Vec<String>, ConfigError> {
    let keys: Vec<String> = get(var)
        .unwrap_or_default()
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .collect();
    for key in &keys {
        donka_shared::cipher::Cipher::from_base64(key)
            .map_err(|err| invalid(var, &err.to_string()))?;
    }
    Ok(keys)
}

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

/// Explanations are on only when an endpoint is configured; then its key,
/// request format and model are required too.
fn explain_settings(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Option<donka_explain::Settings>, ConfigError> {
    let Some(url) = get("DONKA_EXPLAIN_URL").filter(|v| !v.trim().is_empty()) else {
        if get("DONKA_EXPLAIN_API_KEY").is_some_and(|v| !v.trim().is_empty()) {
            return Err(invalid(
                "DONKA_EXPLAIN_URL",
                "is required when DONKA_EXPLAIN_API_KEY is set (explanations are off without it)",
            ));
        }
        return Ok(None);
    };
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(invalid(
            "DONKA_EXPLAIN_URL",
            "must start with https:// or http://, e.g. https://api.anthropic.com/v1/messages",
        ));
    }
    let api_key = required(
        get,
        "DONKA_EXPLAIN_API_KEY",
        "is required when DONKA_EXPLAIN_URL is set",
    )?;
    let protocol = required(
        get,
        "DONKA_EXPLAIN_API",
        "is required when DONKA_EXPLAIN_URL is set: anthropic or openai",
    )?
    .parse()
    .map_err(|reason: String| invalid("DONKA_EXPLAIN_API", &reason))?;
    let model = required(
        get,
        "DONKA_EXPLAIN_MODEL",
        "is required when DONKA_EXPLAIN_URL is set: the model name the endpoint expects",
    )?;
    let fallbacks = boolean(get, "DONKA_EXPLAIN_FALLBACKS", false)?;
    if fallbacks && protocol != donka_explain::Protocol::Anthropic {
        return Err(invalid(
            "DONKA_EXPLAIN_FALLBACKS",
            "applies only when DONKA_EXPLAIN_API is anthropic",
        ));
    }
    Ok(Some(donka_explain::Settings {
        url,
        api_key,
        protocol,
        model,
        timeout: std::time::Duration::from_secs(
            positive(get, "DONKA_EXPLAIN_TIMEOUT_SECONDS")?.unwrap_or(60),
        ),
        fallbacks,
    }))
}

/// The secrets given as files, by setting name: the file's content without trailing newlines.
/// Setting both forms, or naming a file that cannot be read, fails and names the setting.
fn secret_files(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<std::collections::HashMap<&'static str, String>, ConfigError> {
    let mut files = std::collections::HashMap::new();
    for (var, file_var) in SECRET_SETTINGS {
        let Some(path) = get(file_var).filter(|v| !v.trim().is_empty()) else {
            continue;
        };
        if get(var).is_some_and(|v| !v.trim().is_empty()) {
            return Err(invalid(
                var,
                &format!("and {file_var} are both set: keep one"),
            ));
        }
        let value = std::fs::read_to_string(path.trim())
            .map_err(|err| invalid(file_var, &format!("cannot be read: {err}")))?;
        files.insert(var, value.trim_end_matches(['\n', '\r']).to_owned());
    }
    Ok(files)
}

fn required(
    get: &impl Fn(&str) -> Option<String>,
    var: &'static str,
    reason: &str,
) -> Result<String, ConfigError> {
    get(var)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(var, reason))
}

/// An optional variable that must be a number greater than zero when set.
/// `DONKA_STABILITY_SHIFTED_AT`: the upper threshold, which cannot sit below the lower one. A
/// configuration that inverted them would report a breach as merely moved, so it fails at start
/// rather than quietly mis-banding every snapshot.
fn stability_shifted_at(get: &impl Fn(&str) -> Option<String>) -> Result<f64, ConfigError> {
    let lower: f64 = positive(get, "DONKA_STABILITY_STABLE_BELOW")?.unwrap_or(0.1);
    let upper: f64 = positive(get, "DONKA_STABILITY_SHIFTED_AT")?.unwrap_or(0.25);
    if upper < lower {
        return Err(invalid(
            "DONKA_STABILITY_SHIFTED_AT",
            "must not be below DONKA_STABILITY_STABLE_BELOW",
        ));
    }
    Ok(upper)
}

fn positive<T>(
    get: &impl Fn(&str) -> Option<String>,
    var: &'static str,
) -> Result<Option<T>, ConfigError>
where
    T: std::str::FromStr + PartialOrd + Default,
{
    get(var)
        .map(|v| match v.parse::<T>() {
            Ok(n) if n > T::default() => Ok(n),
            _ => Err(invalid(var, "must be a positive number")),
        })
        .transpose()
}

/// An `http://` or `https://` address, when set and not blank.
fn http_url(
    get: &impl Fn(&str) -> Option<String>,
    var: &'static str,
) -> Result<Option<String>, ConfigError> {
    match get(var)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
    {
        None => Ok(None),
        Some(url) if url.starts_with("http://") || url.starts_with("https://") => Ok(Some(url)),
        Some(_) => Err(invalid(var, "must be an http:// or https:// address")),
    }
}

/// The largest document the library takes: under the 16 MB cap on a request body.
pub const MAX_DOCUMENT_BYTES: usize = 15 * 1024 * 1024;

fn document_max_bytes(get: &impl Fn(&str) -> Option<String>) -> Result<usize, ConfigError> {
    let bytes: usize = positive(get, "DONKA_DOCUMENT_MAX_BYTES")?
        .unwrap_or(donka_authoring::documents::DEFAULT_MAX_BYTES);
    if bytes > MAX_DOCUMENT_BYTES {
        return Err(invalid(
            "DONKA_DOCUMENT_MAX_BYTES",
            "must be at most 15728640 (15 MB)",
        ));
    }
    Ok(bytes)
}

/// `DONKA_PUBLISH_ADDRESS`: where Compose publishes Studio's and the Runtime's
/// ports (DNK-86), as `donka-admin init` wrote it (`[::1]` for IPv6); unset
/// outside such an installation.
fn publish_address(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Option<std::net::IpAddr>, ConfigError> {
    let Some(value) = get("DONKA_PUBLISH_ADDRESS") else {
        return Ok(None);
    };
    let bare = value
        .trim()
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or(value.trim());
    bare.parse::<std::net::IpAddr>().map(Some).map_err(|_| {
        invalid(
            "DONKA_PUBLISH_ADDRESS",
            "must be an IP address, e.g. 127.0.0.1",
        )
    })
}

/// `DONKA_TRUSTED_PROXIES`: comma-separated addresses or CIDR ranges; none by default.
fn trusted_proxies(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Vec<ipnet::IpNet>, ConfigError> {
    let Some(list) = get("DONKA_TRUSTED_PROXIES") else {
        return Ok(Vec::new());
    };
    list.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry
                .parse::<ipnet::IpNet>()
                .or_else(|_| entry.parse::<std::net::IpAddr>().map(ipnet::IpNet::from))
                .map_err(|_| {
                    invalid(
                        "DONKA_TRUSTED_PROXIES",
                        "must list IP addresses or CIDR ranges, e.g. 10.0.0.5,172.16.0.0/12",
                    )
                })
        })
        .collect()
}

/// The services `donka-admin doctor` checks beside Studio: the Runtime and Fieldkit, at their
/// Compose addresses unless `DONKA_DOCTOR_SERVICES` gives others.
fn doctor_services(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Vec<(&'static str, String)>, ConfigError> {
    const VAR: &str = "DONKA_DOCTOR_SERVICES";
    let mut services = vec![
        ("runtime", "http://runtime:8080".to_owned()),
        ("fieldkit", "http://fieldkit:8070".to_owned()),
    ];
    let Some(value) = get(VAR).filter(|v| !v.trim().is_empty()) else {
        return Ok(services);
    };
    services.clear();
    for entry in value.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let (name, url) = entry.split_once('=').ok_or_else(|| {
            invalid(
                VAR,
                "must list name=url pairs, e.g. runtime=http://runtime:8080",
            )
        })?;
        let name = match name.trim() {
            "runtime" => "runtime",
            "fieldkit" => "fieldkit",
            _ => return Err(invalid(VAR, "names are runtime and fieldkit")),
        };
        let url = url.trim();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(invalid(VAR, "each address starts with http:// or https://"));
        }
        services.push((name, url.to_owned()));
    }
    Ok(services)
}

/// `DONKA_LOG_FORMAT`: `json` (the default) or `text`.
fn readable_logs(get: &impl Fn(&str) -> Option<String>) -> Result<bool, ConfigError> {
    match get("DONKA_LOG_FORMAT").map(|v| v.trim().to_ascii_lowercase()) {
        None => Ok(false),
        Some(v) if v.is_empty() || v == "json" => Ok(false),
        Some(v) if v == "text" => Ok(true),
        Some(_) => Err(invalid("DONKA_LOG_FORMAT", "must be json or text")),
    }
}

fn boolean(
    get: &impl Fn(&str) -> Option<String>,
    var: &'static str,
    default: bool,
) -> Result<bool, ConfigError> {
    match get(var).as_deref() {
        None => Ok(default),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(_) => Err(invalid(var, "must be true or false")),
    }
}

fn validate_base_path(path: &str) -> Result<(), ConfigError> {
    let well_formed = path.len() > 1
        && path.starts_with('/')
        && !path.ends_with('/')
        && !path.contains("//")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'));
    if well_formed {
        Ok(())
    } else {
        Err(invalid(
            "DONKA_API_BASE_PATH",
            "must start with '/', not end with '/', and use only letters, digits, '-', '_', '.'",
        ))
    }
}

/// `DONKA_MODULES`: module names separated by commas or spaces; empty turns them all off.
fn modules(get: &impl Fn(&str) -> Option<String>) -> Result<Option<BTreeSet<Module>>, ConfigError> {
    let Some(value) = get("DONKA_MODULES") else {
        return Ok(None);
    };
    value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|name| !name.is_empty())
        .map(|name| {
            Module::parse(name).ok_or_else(|| {
                invalid(
                    "DONKA_MODULES",
                    &format!(
                        "`{name}` is not a module: explain, connectors, analysis or authoring"
                    ),
                )
            })
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

/// The modules turned on, less authoring when no language model is configured: it has nothing
/// to ask then (DNK-109). `None` turns every module on.
pub fn modules_with_a_model(
    enabled: Option<BTreeSet<Module>>,
    has_model: bool,
) -> Option<BTreeSet<Module>> {
    if has_model {
        return enabled;
    }
    let mut on = enabled.unwrap_or_else(|| Module::ALL.into_iter().collect());
    on.remove(&Module::Authoring);
    Some(on)
}

/// The Runtime's connector destinations as Studio reads them (DNK-84).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorHosts {
    /// Every host a connector may call.
    pub hosts: Vec<String>,
    /// Per secret name (upper case), the hosts it may be sent to.
    pub secrets: BTreeMap<String, Vec<String>>,
}

impl ConnectorHosts {
    /// The check the Runtime makes before each call.
    pub fn destinations(&self) -> donka_engine::Destinations {
        donka_engine::Destinations {
            hosts: self.hosts.clone(),
            secrets: self.secrets.clone().into_iter().collect(),
        }
    }
}

/// `DONKA_CONNECTOR_ALLOWED_HOSTS` (hosts separated by commas) and `DONKA_CONNECTOR_HOSTS`
/// (`NAME=host,host;OTHER=host`): the Runtime's connector destinations, known only when the first
/// is set.
fn connector_destinations(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Option<ConnectorHosts>, ConfigError> {
    let hosts = |list: &str| -> Vec<String> {
        list.split(',')
            .map(str::trim)
            .filter(|host| !host.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let Some(allowed) = get("DONKA_CONNECTOR_ALLOWED_HOSTS") else {
        return Ok(None);
    };
    let mut secrets = BTreeMap::new();
    for entry in get("DONKA_CONNECTOR_HOSTS")
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        let (name, list) = entry.split_once('=').ok_or_else(|| {
            invalid(
                "DONKA_CONNECTOR_HOSTS",
                "must read NAME=host,host;OTHER=host",
            )
        })?;
        secrets.insert(name.trim().to_ascii_uppercase(), hosts(list));
    }
    Ok(Some(ConnectorHosts {
        hosts: hosts(&allowed),
        secrets,
    }))
}

fn invalid(var: &'static str, reason: &str) -> ConfigError {
    ConfigError {
        var,
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const REQUIRED: [(&str, &str); 7] = [
        ("DATABASE_URL", "postgres://donka@localhost/donka"),
        ("DONKA_SMTP_URL", "smtp://localhost:1025"),
        ("DONKA_SMTP_FROM", "donka@bank.example"),
        ("DONKA_STORAGE_URL", "s3://donka-releases"),
        (
            "DONKA_DECISION_LOG_KEY",
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",
        ),
        (
            "DONKA_SECOND_STEP_KEY",
            "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8=",
        ),
        (
            "DONKA_PERSON_INDEX_KEY",
            "QEFCQ0RFRkdISUpLTE1OT1BRUlNUVVZXWFlaW1xdXl8=",
        ),
    ];

    /// Loads with the required variables set, unless the test overrides them.
    fn load(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let mut map: HashMap<String, String> = REQUIRED
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        map.extend(vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults_work_without_any_variable() {
        let config = load(&[]).unwrap();
        assert_eq!(config.api_base_path, "/api/v1");
        assert_eq!(config.listen.port(), 8080);
        assert_eq!(config.engine_workers, None);
        assert!(config.db_migrate);
        assert_eq!(config.db_max_connections, 10);
        assert!(config.cookie_secure);
        assert!(!config.otel_enabled);
        assert!(!config.model_trace_content);
        assert_eq!(config.session_idle_minutes, 480);
        assert_eq!(config.sign_in_max_failures, 5);
        assert_eq!(config.sign_in_lock_minutes, 15);
        assert_eq!(config.public_url, "http://localhost:8080");
        assert_eq!(config.bootstrap_admin_email, None);
        assert_eq!(config.default_locale, Locale::En);
        assert_eq!(config.invitation_link_hours, 72);
        assert_eq!(config.password_reset_link_minutes, 30);
        assert_eq!(config.email_max_attempts, 10);
        assert_eq!(config.web_dir, None);
        assert_eq!(config.decision_log_retention_days, 1825);
        assert!(config.oidc.is_none());
        assert!(config.local_sign_in_allowlist.is_empty());
    }

    #[test]
    fn oidc_requires_complete_credentials_and_redacts_its_secret() {
        assert_eq!(
            load(&[("DONKA_OIDC_ISSUER", "https://id.example.test")])
                .unwrap_err()
                .var,
            "DONKA_OIDC_CLIENT_ID"
        );
        let config = load(&[
            ("DONKA_OIDC_ISSUER", "https://id.example.test/realm"),
            ("DONKA_OIDC_CLIENT_ID", "donka"),
            ("DONKA_OIDC_CLIENT_SECRET", "never-print-this"),
            ("DONKA_OIDC_ADMIN_GROUP", "studio-admins"),
            ("DONKA_LOCAL_SIGN_IN_ALLOWLIST", " Admin@bank.example, "),
        ])
        .unwrap();
        let oidc = config.oidc.unwrap();
        assert_eq!(oidc.scopes, vec!["openid", "profile", "email"]);
        assert_eq!(oidc.administrator_group.as_deref(), Some("studio-admins"));
        assert!(!format!("{oidc:?}").contains("never-print-this"));
        assert_eq!(
            config.local_sign_in_allowlist,
            vec!["admin@bank.example".to_owned()]
        );
    }

    #[test]
    fn the_decision_log_key_is_required_and_checked() {
        for bad in ["", "too-short", "AAECAwQFBgcICQoLDA0ODw=="] {
            assert_eq!(
                load(&[("DONKA_DECISION_LOG_KEY", bad)]).unwrap_err().var,
                "DONKA_DECISION_LOG_KEY",
                "{bad}"
            );
        }
        assert_eq!(
            load(&[("DONKA_DECISION_LOG_RETENTION_DAYS", "0")])
                .unwrap_err()
                .var,
            "DONKA_DECISION_LOG_RETENTION_DAYS"
        );
        let config = load(&[("DONKA_DECISION_LOG_RETENTION_DAYS", "365")]).unwrap();
        assert_eq!(config.decision_log_retention_days, 365);
    }

    /// A file holding `content`, removed when the test ends.
    struct SecretFile(std::path::PathBuf);

    impl SecretFile {
        fn new(name: &str, content: &str) -> Self {
            let path = std::env::temp_dir().join(format!("donka-{}-{name}", std::process::id()));
            std::fs::write(&path, content).unwrap();
            Self(path)
        }

        fn path(&self) -> &str {
            self.0.to_str().unwrap()
        }
    }

    impl Drop for SecretFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// Loads with the required variables set, without `skip`, plus `vars`.
    fn load_without(skip: &str, vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let mut map: HashMap<String, String> = REQUIRED
            .iter()
            .filter(|(k, _)| *k != skip)
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        map.extend(vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn every_secret_setting_can_be_a_file() {
        let key = "QEFCQ0RFRkdISUpLTE1OT1BRUlNUVVZXWFlaW1xdXl8=";
        let file = SecretFile::new("person-key", &format!("{key}\n\n"));
        let config = load_without(
            "DONKA_PERSON_INDEX_KEY",
            &[("DONKA_PERSON_INDEX_KEY_FILE", file.path())],
        )
        .unwrap();
        assert_eq!(
            config.person_index_key, key,
            "trailing newlines are trimmed"
        );

        let database = SecretFile::new("database", "postgres://donka:s3cret@db/donka\n");
        let config =
            load_without("DATABASE_URL", &[("DATABASE_URL_FILE", database.path())]).unwrap();
        assert_eq!(config.database_url, "postgres://donka:s3cret@db/donka");

        let storage = SecretFile::new("storage", "minio-secret");
        let config = load(&[("DONKA_STORAGE_SECRET_ACCESS_KEY_FILE", storage.path())]).unwrap();
        assert!(config.storage_options.contains(&(
            "aws_secret_access_key".to_owned(),
            "minio-secret".to_owned()
        )));

        // Every secret setting has its file form, and only secret settings do.
        for (var, file_var) in SECRET_SETTINGS {
            assert_eq!(file_var, format!("{var}_FILE"));
        }
    }

    #[test]
    fn a_secret_given_twice_or_an_unreadable_file_fails_and_is_named() {
        let file = SecretFile::new("twice", "QEFCQ0RFRkdISUpLTE1OT1BRUlNUVVZXWFlaW1xdXl8=");
        let err = load(&[("DONKA_PERSON_INDEX_KEY_FILE", file.path())]).unwrap_err();
        assert_eq!(err.var, "DONKA_PERSON_INDEX_KEY");
        assert!(
            err.reason
                .contains("DONKA_PERSON_INDEX_KEY_FILE are both set"),
            "{err}"
        );

        let err = load_without(
            "DONKA_SECOND_STEP_KEY",
            &[(
                "DONKA_SECOND_STEP_KEY_FILE",
                "/nonexistent/donka-second-step-key",
            )],
        )
        .unwrap_err();
        assert_eq!(err.var, "DONKA_SECOND_STEP_KEY_FILE");
        assert!(err.reason.starts_with("cannot be read"), "{err}");

        // A file holding a bad value is checked like the variable.
        let bad = SecretFile::new("bad-key", "too-short\n");
        let err = load_without(
            "DONKA_DECISION_LOG_KEY",
            &[("DONKA_DECISION_LOG_KEY_FILE", bad.path())],
        )
        .unwrap_err();
        assert_eq!(err.var, "DONKA_DECISION_LOG_KEY");
    }

    #[test]
    fn the_person_index_key_is_required_and_checked() {
        for bad in ["", "too-short", "AAECAwQFBgcICQoLDA0ODw=="] {
            assert_eq!(
                load(&[("DONKA_PERSON_INDEX_KEY", bad)]).unwrap_err().var,
                "DONKA_PERSON_INDEX_KEY",
                "{bad}"
            );
        }
    }

    #[test]
    fn the_second_step_key_is_required_and_checked() {
        for bad in ["", "too-short", "AAECAwQFBgcICQoLDA0ODw=="] {
            assert_eq!(
                load(&[("DONKA_SECOND_STEP_KEY", bad)]).unwrap_err().var,
                "DONKA_SECOND_STEP_KEY",
                "{bad}"
            );
        }
        let previous = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
        let config = load(&[("DONKA_SECOND_STEP_PREVIOUS_KEYS", previous)]).unwrap();
        assert_eq!(config.second_step_previous_keys, vec![previous]);
        assert_eq!(
            load(&[("DONKA_SECOND_STEP_PREVIOUS_KEYS", "nope")])
                .unwrap_err()
                .var,
            "DONKA_SECOND_STEP_PREVIOUS_KEYS"
        );
    }

    #[test]
    fn the_second_step_policy_defaults_to_none() {
        assert_eq!(load(&[]).unwrap().mfa_required, MfaRequired::None);
        for (value, policy) in [
            ("none", MfaRequired::None),
            ("privileged", MfaRequired::Privileged),
            ("all", MfaRequired::All),
        ] {
            assert_eq!(
                load(&[("DONKA_MFA_REQUIRED", value)]).unwrap().mfa_required,
                policy
            );
        }
        assert_eq!(
            load(&[("DONKA_MFA_REQUIRED", "admins")]).unwrap_err().var,
            "DONKA_MFA_REQUIRED"
        );
    }

    #[test]
    fn the_packs_folder_is_optional() {
        assert_eq!(load(&[]).unwrap().packs_dir, None);
        assert_eq!(
            load(&[("DONKA_PACKS_DIR", "/srv/packs")])
                .unwrap()
                .packs_dir,
            Some(PathBuf::from("/srv/packs"))
        );
    }

    #[test]
    fn studio_checks_for_new_releases_unless_told_not_to() {
        assert_eq!(
            load(&[]).unwrap().update_check_url.as_deref(),
            Some(crate::updates::DEFAULT_URL)
        );
        let mirror =
            load(&[("DONKA_UPDATE_CHECK_URL", "https://feed.bank.example/latest")]).unwrap();
        assert_eq!(
            mirror.update_check_url.as_deref(),
            Some("https://feed.bank.example/latest")
        );
        assert_eq!(
            load(&[("DONKA_UPDATE_CHECK", "false")])
                .unwrap()
                .update_check_url,
            None
        );
        assert!(load(&[("DONKA_UPDATE_CHECK", "no")]).is_err());
    }

    #[test]
    fn stability_defaults_are_off_and_its_thresholds_cannot_invert() {
        let config = load(&[]).unwrap();
        assert_eq!(config.stability_stable_below, 0.1);
        assert_eq!(config.stability_shifted_at, 0.25);
        assert_eq!(config.stability_minimum_bin, 5);
        assert!(
            !config.stability_alerts,
            "an upgrade must not start sending mail"
        );

        let configured = load(&[
            ("DONKA_STABILITY_STABLE_BELOW", "0.05"),
            ("DONKA_STABILITY_SHIFTED_AT", "0.15"),
            ("DONKA_STABILITY_MINIMUM_BIN", "20"),
            ("DONKA_STABILITY_ALERTS", "true"),
        ])
        .unwrap();
        assert_eq!(configured.stability_stable_below, 0.05);
        assert_eq!(configured.stability_shifted_at, 0.15);
        assert_eq!(configured.stability_minimum_bin, 20);
        assert!(configured.stability_alerts);

        // Inverted thresholds would report a breach as merely moved, so they fail at start.
        assert_eq!(
            load(&[
                ("DONKA_STABILITY_STABLE_BELOW", "0.3"),
                ("DONKA_STABILITY_SHIFTED_AT", "0.2"),
            ])
            .unwrap_err()
            .var,
            "DONKA_STABILITY_SHIFTED_AT"
        );
        // Equal thresholds are allowed: the band check reports a breach at the boundary.
        assert!(load(&[
            ("DONKA_STABILITY_STABLE_BELOW", "0.2"),
            ("DONKA_STABILITY_SHIFTED_AT", "0.2"),
        ])
        .is_ok());
        assert!(load(&[("DONKA_STABILITY_MINIMUM_BIN", "0")]).is_err());
        assert!(load(&[("DONKA_STABILITY_STABLE_BELOW", "-1")]).is_err());
    }

    #[test]
    fn the_doctor_checks_the_runtime_and_fieldkit_where_compose_runs_them() {
        assert_eq!(
            load(&[]).unwrap().doctor_services,
            [
                ("runtime", "http://runtime:8080".to_owned()),
                ("fieldkit", "http://fieldkit:8070".to_owned())
            ]
        );
        assert_eq!(
            load(&[("DONKA_DOCTOR_SERVICES", "runtime=https://rt.bank.example")])
                .unwrap()
                .doctor_services,
            [("runtime", "https://rt.bank.example".to_owned())]
        );
        for value in ["runtime", "other=http://x", "runtime=ftp://x"] {
            assert_eq!(
                load(&[("DONKA_DOCTOR_SERVICES", value)]).unwrap_err().var,
                "DONKA_DOCTOR_SERVICES"
            );
        }
    }

    #[test]
    fn logs_are_json_unless_text_is_asked_for() {
        assert!(!load(&[]).unwrap().readable_logs);
        assert!(!load(&[("DONKA_LOG_FORMAT", "json")]).unwrap().readable_logs);
        assert!(
            load(&[("DONKA_LOG_FORMAT", " Text ")])
                .unwrap()
                .readable_logs
        );
        assert_eq!(
            load(&[("DONKA_LOG_FORMAT", "xml")]).unwrap_err().var,
            "DONKA_LOG_FORMAT"
        );
    }

    #[test]
    fn authoring_needs_a_language_model_and_may_name_its_own() {
        let explain = [
            (
                "DONKA_EXPLAIN_URL",
                "http://ollama:11434/v1/chat/completions",
            ),
            ("DONKA_EXPLAIN_API_KEY", "ollama"),
            ("DONKA_EXPLAIN_API", "openai"),
            ("DONKA_EXPLAIN_MODEL", "qwen3:8b"),
        ];
        let config = load(&explain).unwrap();
        assert_eq!(config.authoring_model, None);
        assert_eq!(config.authoring_attempts, 3);
        assert_eq!(config.authoring_drafts, 1);
        let mut other = explain.to_vec();
        other.push(("DONKA_AUTHORING_MODEL", " qwen3:14b "));
        other.push(("DONKA_AUTHORING_ATTEMPTS", "5"));
        let config = load(&other).unwrap();
        assert_eq!(config.authoring_model.as_deref(), Some("qwen3:14b"));
        assert_eq!(config.authoring_attempts, 5);
        assert_eq!(
            load(&[("DONKA_AUTHORING_MODEL", "qwen3:14b")])
                .unwrap_err()
                .var,
            "DONKA_AUTHORING_MODEL"
        );
        assert_eq!(
            load(&[("DONKA_AUTHORING_ATTEMPTS", "0")]).unwrap_err().var,
            "DONKA_AUTHORING_ATTEMPTS"
        );
        let mut three = explain.to_vec();
        three.push(("DONKA_AUTHORING_DRAFTS", "3"));
        assert_eq!(load(&three).unwrap().authoring_drafts, 3);
        for wrong in ["0", "4", "many"] {
            assert_eq!(
                load(&[("DONKA_AUTHORING_DRAFTS", wrong)]).unwrap_err().var,
                "DONKA_AUTHORING_DRAFTS"
            );
        }
    }

    #[test]
    fn the_authoring_model_is_read_alone_for_the_accuracy_measure() {
        let lookup = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert_eq!(authoring_model_from_lookup(lookup(&[])).unwrap(), None);
        let (settings, attempts) = authoring_model_from_lookup(lookup(&[
            (
                "DONKA_EXPLAIN_URL",
                "http://ollama:11434/v1/chat/completions",
            ),
            ("DONKA_EXPLAIN_API_KEY", "ollama"),
            ("DONKA_EXPLAIN_API", "openai"),
            ("DONKA_EXPLAIN_MODEL", "qwen3:8b"),
            ("DONKA_AUTHORING_MODEL", "qwen3:14b"),
            ("DONKA_AUTHORING_ATTEMPTS", "2"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(settings.model, "qwen3:14b");
        assert_eq!(attempts, 2);
        assert_eq!(
            authoring_model_from_lookup(lookup(&[("DONKA_AUTHORING_MODEL", "x")]))
                .unwrap_err()
                .var,
            "DONKA_AUTHORING_MODEL"
        );
    }

    #[test]
    fn documents_can_be_read_by_docling_and_a_vision_model() {
        let config = load(&[]).unwrap();
        assert_eq!(config.document_reader_url, None);
        assert_eq!(config.document_reader_timeout_seconds, 300);
        assert_eq!(config.document_vision_model, None);
        let config = load(&[
            ("DONKA_DOCUMENT_READER_URL", "http://docling:5001"),
            ("DONKA_DOCUMENT_READER_API_KEY", " key "),
            ("DONKA_DOCUMENT_READER_TIMEOUT_SECONDS", "120"),
            (
                "DONKA_EXPLAIN_URL",
                "http://ollama:11434/v1/chat/completions",
            ),
            ("DONKA_EXPLAIN_API_KEY", "ollama"),
            ("DONKA_EXPLAIN_API", "openai"),
            ("DONKA_EXPLAIN_MODEL", "qwen3:8b"),
            ("DONKA_DOCUMENT_VISION_MODEL", "qwen2.5vl:7b"),
        ])
        .unwrap();
        assert_eq!(
            config.document_reader_url.as_deref(),
            Some("http://docling:5001")
        );
        assert_eq!(config.document_reader_api_key.as_deref(), Some("key"));
        assert_eq!(config.document_reader_timeout_seconds, 120);
        assert_eq!(
            config.document_vision_model.as_deref(),
            Some("qwen2.5vl:7b")
        );
        assert_eq!(
            load(&[("DONKA_DOCUMENT_READER_URL", "docling:5001")])
                .unwrap_err()
                .var,
            "DONKA_DOCUMENT_READER_URL"
        );
        assert_eq!(
            load(&[("DONKA_DOCUMENT_VISION_MODEL", "qwen2.5vl:7b")])
                .unwrap_err()
                .var,
            "DONKA_DOCUMENT_VISION_MODEL"
        );
    }

    #[test]
    fn the_library_takes_documents_up_to_a_bound() {
        assert_eq!(load(&[]).unwrap().document_max_bytes, 10 * 1024 * 1024);
        assert_eq!(
            load(&[("DONKA_DOCUMENT_MAX_BYTES", "2000000")])
                .unwrap()
                .document_max_bytes,
            2_000_000
        );
        for value in ["0", "16000000", "ten"] {
            assert_eq!(
                load(&[("DONKA_DOCUMENT_MAX_BYTES", value)])
                    .unwrap_err()
                    .var,
                "DONKA_DOCUMENT_MAX_BYTES"
            );
        }
    }

    #[test]
    fn authoring_is_off_without_a_language_model() {
        let all = modules_with_a_model(None, false).unwrap();
        assert!(!all.contains(&Module::Authoring));
        assert_eq!(all.len(), Module::ALL.len() - 1);
        assert_eq!(modules_with_a_model(None, true), None);
        let some = BTreeSet::from([Module::Authoring, Module::Explain]);
        assert_eq!(
            modules_with_a_model(Some(some.clone()), false),
            Some(BTreeSet::from([Module::Explain]))
        );
        assert_eq!(modules_with_a_model(Some(some.clone()), true), Some(some));
    }

    #[test]
    fn modules_narrow_the_licence_or_leave_it_whole() {
        assert_eq!(load(&[]).unwrap().modules, None);
        assert_eq!(
            load(&[("DONKA_MODULES", "explain, connectors")])
                .unwrap()
                .modules,
            Some(BTreeSet::from([Module::Explain, Module::Connectors]))
        );
        assert_eq!(
            load(&[("DONKA_MODULES", "")]).unwrap().modules,
            Some(BTreeSet::new())
        );
        assert_eq!(
            load(&[("DONKA_MODULES", "explain,scoring")])
                .unwrap_err()
                .var,
            "DONKA_MODULES"
        );
    }

    #[test]
    fn the_licence_file_is_optional() {
        assert_eq!(load(&[]).unwrap().licence_file, None);
        assert_eq!(
            load(&[("DONKA_LICENCE_FILE", "/etc/donka/licence.json")])
                .unwrap()
                .licence_file,
            Some(PathBuf::from("/etc/donka/licence.json"))
        );
    }

    #[test]
    fn the_demo_is_off_unless_asked_for() {
        assert!(!load(&[]).unwrap().demo);
        assert!(load(&[("DONKA_DEMO", "true")]).unwrap().demo);
        assert_eq!(
            load(&[("DONKA_DEMO", "maybe")]).unwrap_err().var,
            "DONKA_DEMO"
        );
    }

    #[test]
    fn demo_visitors_and_the_free_plan_are_off_unless_asked_for() {
        let config = load(&[]).unwrap();
        assert!(!config.demo_visitors);
        assert!(!config.free_plan);
        let config = load(&[
            ("DONKA_DEMO", "true"),
            ("DONKA_DEMO_VISITORS", "true"),
            ("DONKA_FREE_PLAN", "true"),
        ])
        .unwrap();
        assert!(config.demo_visitors);
        assert!(config.free_plan);
        // Visitors join the demo project, so they need the demo.
        assert_eq!(
            load(&[("DONKA_DEMO_VISITORS", "true")]).unwrap_err().var,
            "DONKA_DEMO_VISITORS"
        );
    }

    #[test]
    fn studio_serves_the_demo_bureau_only_when_given_its_key() {
        assert_eq!(load(&[]).unwrap().demo_bureau_key, None);
        let config = load(&[("DONKA_DEMO", "true"), ("DONKA_DEMO_BUREAU_KEY", "k")]).unwrap();
        assert_eq!(config.demo_bureau_key.as_deref(), Some("k"));
        assert_eq!(
            load(&[("DONKA_DEMO_BUREAU_KEY", "k")]).unwrap_err().var,
            "DONKA_DEMO_BUREAU_KEY"
        );
    }

    #[test]
    fn studio_wires_fieldkit_only_in_a_demo() {
        assert_eq!(load(&[]).unwrap().demo_fieldkit_dir, None);
        let dir = "/var/lib/donka/wiring/fieldkit";
        let config = load(&[("DONKA_DEMO", "true"), ("DONKA_DEMO_FIELDKIT_DIR", dir)]).unwrap();
        assert_eq!(config.demo_fieldkit_dir, Some(PathBuf::from(dir)));
        assert_eq!(
            load(&[("DONKA_DEMO_FIELDKIT_DIR", dir)]).unwrap_err().var,
            "DONKA_DEMO_FIELDKIT_DIR"
        );
    }

    #[test]
    fn the_runtime_log_token_file_is_optional() {
        assert_eq!(load(&[]).unwrap().runtime_log_token_file, None);
        let file = "/var/lib/donka/wiring/staging-decision-log-token";
        assert_eq!(
            load(&[("DONKA_RUNTIME_LOG_TOKEN_FILE", file)])
                .unwrap()
                .runtime_log_token_file,
            Some(PathBuf::from(file))
        );
    }

    #[test]
    fn previous_decision_log_keys_are_optional_and_checked() {
        assert!(load(&[]).unwrap().decision_log_previous_keys.is_empty());
        let (a, b) = (
            "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=",
            "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=",
        );
        let config =
            load(&[("DONKA_DECISION_LOG_PREVIOUS_KEYS", &format!(" {a},\n{b} "))]).unwrap();
        assert_eq!(config.decision_log_previous_keys, vec![a, b]);
        assert_eq!(
            load(&[("DONKA_DECISION_LOG_PREVIOUS_KEYS", &format!("{a},nope"))])
                .unwrap_err()
                .var,
            "DONKA_DECISION_LOG_PREVIOUS_KEYS"
        );
    }

    #[test]
    fn explanations_are_off_unless_an_endpoint_is_configured() {
        assert_eq!(load(&[]).unwrap().explain, None);
        assert_eq!(
            load(&[("DONKA_EXPLAIN_API_KEY", "k")]).unwrap_err().var,
            "DONKA_EXPLAIN_URL"
        );
        let on = [
            (
                "DONKA_EXPLAIN_URL",
                "https://llm.bank.example/v1/chat/completions",
            ),
            ("DONKA_EXPLAIN_API_KEY", "k"),
            ("DONKA_EXPLAIN_API", "openai"),
            ("DONKA_EXPLAIN_MODEL", "local-model"),
        ];
        let explain = load(&on).unwrap().explain.unwrap();
        assert_eq!(explain.protocol, donka_explain::Protocol::OpenAi);
        assert_eq!(explain.model, "local-model");
        assert_eq!(explain.timeout, std::time::Duration::from_secs(60));
        assert!(!explain.fallbacks);

        // Each of the others is required once the endpoint is set, and checked.
        for (missing, _) in &on[1..] {
            let vars: Vec<_> = on.iter().copied().filter(|(k, _)| k != missing).collect();
            assert_eq!(load(&vars).unwrap_err().var, *missing);
        }
        let with = |extra: (&'static str, &'static str)| {
            let mut vars = on.to_vec();
            vars.retain(|(k, _)| *k != extra.0);
            vars.push(extra);
            load(&vars)
        };
        for bad in [
            ("DONKA_EXPLAIN_URL", "llm.bank.example"),
            ("DONKA_EXPLAIN_API", "gpt"),
            ("DONKA_EXPLAIN_TIMEOUT_SECONDS", "0"),
            ("DONKA_EXPLAIN_FALLBACKS", "true"),
        ] {
            assert_eq!(with(bad).unwrap_err().var, bad.0, "{bad:?}");
        }
        let anthropic = load(&[
            ("DONKA_EXPLAIN_URL", "https://api.anthropic.com/v1/messages"),
            ("DONKA_EXPLAIN_API_KEY", "k"),
            ("DONKA_EXPLAIN_API", "anthropic"),
            ("DONKA_EXPLAIN_MODEL", "claude-opus-5-5"),
            ("DONKA_EXPLAIN_FALLBACKS", "true"),
            ("DONKA_EXPLAIN_TIMEOUT_SECONDS", "90"),
        ])
        .unwrap()
        .explain
        .unwrap();
        assert!(anthropic.fallbacks);
        assert_eq!(anthropic.timeout, std::time::Duration::from_secs(90));
        assert!(
            !format!("{anthropic:?}").contains("\"k\""),
            "the key is never printed"
        );
    }

    #[test]
    fn storage_is_required_and_takes_s3_settings() {
        let config = load(&[]).unwrap();
        assert_eq!(config.storage_url, "s3://donka-releases");
        assert!(config.storage_options.is_empty());
        assert_eq!(config.publish_max_attempts, 10);
        for bad in [" ", "https://bucket", "/var/lib/releases"] {
            assert_eq!(
                load(&[("DONKA_STORAGE_URL", bad)]).unwrap_err().var,
                "DONKA_STORAGE_URL",
                "{bad}"
            );
        }
        let minio = load(&[
            ("DONKA_STORAGE_ENDPOINT", "http://localhost:9000"),
            ("DONKA_STORAGE_REGION", "us-east-1"),
            ("DONKA_STORAGE_ACCESS_KEY_ID", "donka"),
            ("DONKA_STORAGE_SECRET_ACCESS_KEY", "donka-secret"),
            ("DONKA_PUBLISH_MAX_ATTEMPTS", "3"),
        ])
        .unwrap();
        assert!(minio
            .storage_options
            .contains(&("aws_allow_http".into(), "true".into())));
        assert!(minio
            .storage_options
            .contains(&("aws_endpoint".into(), "http://localhost:9000".into())));
        assert_eq!(minio.storage_options.len(), 5);
        assert_eq!(minio.publish_max_attempts, 3);
        assert_eq!(
            load(&[("DONKA_PUBLISH_MAX_ATTEMPTS", "0")])
                .unwrap_err()
                .var,
            "DONKA_PUBLISH_MAX_ATTEMPTS"
        );
    }

    #[test]
    fn the_web_app_needs_the_api_where_it_calls_it() {
        let config = load(&[("DONKA_WEB_DIR", "/srv/web")]).unwrap();
        assert_eq!(config.web_dir, Some(PathBuf::from("/srv/web")));
        let err = load(&[
            ("DONKA_WEB_DIR", "/srv/web"),
            ("DONKA_API_BASE_PATH", "/studio/api"),
        ])
        .unwrap_err();
        assert_eq!(err.var, "DONKA_API_BASE_PATH");
    }

    #[test]
    fn email_settings_are_required_and_validated() {
        for var in ["DONKA_SMTP_URL", "DONKA_SMTP_FROM"] {
            assert_eq!(load(&[(var, " ")]).unwrap_err().var, var);
        }
        assert_eq!(
            load(&[("DONKA_DEFAULT_LOCALE", "fr")])
                .unwrap()
                .default_locale,
            Locale::Fr
        );
        for (var, bad) in [
            ("DONKA_DEFAULT_LOCALE", "de"),
            ("DONKA_INVITATION_LINK_HOURS", "0"),
            ("DONKA_PASSWORD_RESET_LINK_MINUTES", "-5"),
            ("DONKA_EMAIL_MAX_ATTEMPTS", "many"),
        ] {
            assert_eq!(load(&[(var, bad)]).unwrap_err().var, var, "{var}={bad}");
        }
    }

    #[test]
    fn sign_in_settings_are_validated() {
        assert!(
            !load(&[("DONKA_COOKIE_SECURE", "false")])
                .unwrap()
                .cookie_secure
        );
        for (var, bad) in [
            ("DONKA_COOKIE_SECURE", "yes"),
            ("DONKA_SESSION_IDLE_MINUTES", "0"),
            ("DONKA_SIGN_IN_MAX_FAILURES", "-1"),
            ("DONKA_SIGN_IN_LOCK_MINUTES", "soon"),
            ("DONKA_PUBLIC_URL", "studio.bank.example"),
            ("DONKA_PUBLIC_URL", "https://studio.bank.example/"),
        ] {
            assert_eq!(load(&[(var, bad)]).unwrap_err().var, var, "{var}={bad}");
        }
    }

    #[test]
    fn database_url_is_required() {
        let err = Config::from_lookup(|_| None).unwrap_err();
        assert_eq!(err.var, "DATABASE_URL");
        assert_eq!(
            load(&[("DATABASE_URL", "  ")]).unwrap_err().var,
            "DATABASE_URL"
        );
    }

    #[test]
    fn database_settings_are_validated() {
        assert!(!load(&[("DONKA_DB_MIGRATE", "false")]).unwrap().db_migrate);
        assert_eq!(
            load(&[("DONKA_DB_MIGRATE", "no")]).unwrap_err().var,
            "DONKA_DB_MIGRATE"
        );
        assert_eq!(
            load(&[("DONKA_DB_MAX_CONNECTIONS", "0")]).unwrap_err().var,
            "DONKA_DB_MAX_CONNECTIONS"
        );
    }

    #[test]
    fn base_path_can_be_changed() {
        let config = load(&[("DONKA_API_BASE_PATH", "/studio/api/v2")]).unwrap();
        assert_eq!(config.api_base_path, "/studio/api/v2");
    }

    #[test]
    fn a_malformed_base_path_names_the_variable() {
        for bad in ["api/v1", "/api/v1/", "/", "/api//v1", "/api v1"] {
            let err = load(&[("DONKA_API_BASE_PATH", bad)]).unwrap_err();
            assert_eq!(err.var, "DONKA_API_BASE_PATH", "{bad}");
        }
    }

    #[test]
    fn rate_limits_and_trusted_proxies() {
        let config = load(&[]).unwrap();
        assert_eq!(config.sign_in_rate_limit, 10);
        assert_eq!(config.password_reset_rate_limit, 5);
        assert!(config.trusted_proxies.is_empty());

        let config = load(&[
            ("DONKA_SIGN_IN_RATE_LIMIT", "3"),
            ("DONKA_PASSWORD_RESET_RATE_LIMIT", "1"),
            ("DONKA_TRUSTED_PROXIES", "10.0.0.5, 172.16.0.0/12,::1"),
        ])
        .unwrap();
        assert_eq!(config.sign_in_rate_limit, 3);
        assert_eq!(config.password_reset_rate_limit, 1);
        let proxies: Vec<String> = config
            .trusted_proxies
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(proxies, ["10.0.0.5/32", "172.16.0.0/12", "::1/128"]);

        assert_eq!(
            load(&[("DONKA_TRUSTED_PROXIES", "10.0.0.0/33")])
                .unwrap_err()
                .var,
            "DONKA_TRUSTED_PROXIES"
        );
        assert_eq!(
            load(&[("DONKA_SIGN_IN_RATE_LIMIT", "0")]).unwrap_err().var,
            "DONKA_SIGN_IN_RATE_LIMIT"
        );
    }

    #[test]
    fn invalid_numbers_and_addresses_name_the_variable() {
        assert_eq!(
            load(&[("DONKA_ENGINE_WORKERS", "0")]).unwrap_err().var,
            "DONKA_ENGINE_WORKERS"
        );
        assert_eq!(
            load(&[("DONKA_LISTEN", "8080")]).unwrap_err().var,
            "DONKA_LISTEN"
        );
    }

    #[test]
    fn connector_destinations_are_known_only_when_the_allowed_hosts_are_given() {
        assert!(load(&[]).unwrap().connector_destinations.is_none());
        let known = load(&[
            (
                "DONKA_CONNECTOR_ALLOWED_HOSTS",
                "api.bureau.cm, cbs.bank:8443",
            ),
            (
                "DONKA_CONNECTOR_HOSTS",
                "bureau_api_key=api.bureau.cm;CBS_SECRET=cbs.bank:8443,login.bank",
            ),
        ])
        .unwrap()
        .connector_destinations
        .unwrap();
        assert_eq!(known.hosts, ["api.bureau.cm", "cbs.bank:8443"]);
        assert_eq!(known.secrets["BUREAU_API_KEY"], ["api.bureau.cm"]);
        assert_eq!(known.secrets["CBS_SECRET"], ["cbs.bank:8443", "login.bank"]);
        let none = load(&[("DONKA_CONNECTOR_ALLOWED_HOSTS", "")])
            .unwrap()
            .connector_destinations
            .unwrap();
        assert!(none.hosts.is_empty() && none.secrets.is_empty());
        assert_eq!(
            load(&[
                ("DONKA_CONNECTOR_ALLOWED_HOSTS", "x"),
                ("DONKA_CONNECTOR_HOSTS", "no-equals-sign")
            ])
            .unwrap_err()
            .var,
            "DONKA_CONNECTOR_HOSTS"
        );
    }
}
