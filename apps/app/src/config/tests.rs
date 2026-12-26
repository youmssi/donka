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
    let config = load_without("DATABASE_URL", &[("DATABASE_URL_FILE", database.path())]).unwrap();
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
    let mirror = load(&[("DONKA_UPDATE_CHECK_URL", "https://feed.bank.example/latest")]).unwrap();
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
    let config = load(&[("DONKA_DECISION_LOG_PREVIOUS_KEYS", &format!(" {a},\n{b} "))]).unwrap();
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

#[test]
fn the_measures_read_the_tracing_flags_as_studio_does() {
    let lookup = |pairs: &'static [(&'static str, &'static str)]| {
        move |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        }
    };
    assert_eq!(tracing_from_lookup(lookup(&[])), Ok((false, false)));
    assert_eq!(
        tracing_from_lookup(lookup(&[
            ("DONKA_OTEL_ENABLED", "true"),
            ("DONKA_MODEL_TRACE_CONTENT", "true")
        ])),
        Ok((true, true))
    );
    let err = tracing_from_lookup(lookup(&[("DONKA_OTEL_ENABLED", "yes")])).unwrap_err();
    assert_eq!(err.var, "DONKA_OTEL_ENABLED");
}
