//! How each kind of setting is read and checked: numbers, addresses, lists and flags.

use super::*;

pub(super) fn required(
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
pub(super) fn stability_shifted_at(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<f64, ConfigError> {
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

pub(super) fn positive<T>(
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
pub(super) fn http_url(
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

pub(super) fn document_max_bytes(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<usize, ConfigError> {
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
pub(super) fn publish_address(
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
pub(super) fn trusted_proxies(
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
pub(super) fn doctor_services(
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
pub(super) fn readable_logs(get: &impl Fn(&str) -> Option<String>) -> Result<bool, ConfigError> {
    match get("DONKA_LOG_FORMAT").map(|v| v.trim().to_ascii_lowercase()) {
        None => Ok(false),
        Some(v) if v.is_empty() || v == "json" => Ok(false),
        Some(v) if v == "text" => Ok(true),
        Some(_) => Err(invalid("DONKA_LOG_FORMAT", "must be json or text")),
    }
}

pub(super) fn boolean(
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

pub(super) fn validate_base_path(path: &str) -> Result<(), ConfigError> {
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
pub(super) fn modules(
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Option<BTreeSet<Module>>, ConfigError> {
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

pub(super) fn invalid(var: &'static str, reason: &str) -> ConfigError {
    ConfigError {
        var,
        reason: reason.to_owned(),
    }
}
