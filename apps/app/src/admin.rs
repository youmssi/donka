//! `donka-admin`: the commands an operator runs on the server (DNK-64, DNK-74). It ships in
//! the Studio image next to `donka-app`.
//!
//! ```text
//! docker run --rm -u "$(id -u):$(id -g)" -v "$PWD:/install" -w /install \
//!   ghcr.io/youmssi/donka-studio:<version> donka-admin init [--demo]
//! ```

use donka_app::install::{self, assistant, Explanations, Installation, Outcome, Provided};
use donka_app::upgrade;
use donka_app::upgrade::auto::{self, Role, Window};
use donka_licence::Module;
use std::io::IsTerminal as _;
use std::path::PathBuf;

const USAGE: &str = "usage:
  donka-admin init [--dir <dir>] [--public-url <url>] [--publish-address <ip>] [--admin-email <email>]
                   [--studio-version <tag>] [--runtime-version <tag>] [--registry <host/path>]
                   [--demo] [--offline] [--document-reader] [--role production|staging|demo]
                   [--explain anthropic|openai --explain-url <url> --explain-model <model>]
                   [--auto-upgrade \"<day> <HH:MM>-<HH:MM>\"] [--yes]
      Prepares an installation in <dir> (the current folder by default). On a terminal it asks
      its questions, in English or French, each with a default (the options set them); --yes,
      or no terminal, takes the defaults. It writes donka.yaml (the answers, no secret), the
      secrets as files in secrets/, and from them .env, runtime.env and docker-compose.yml.
      An existing donka.yaml is kept and nothing changes.
      --demo also releases the retail-credit pack to staging at the first start, its bureau
      connector answered by a fake bureau (its key in secrets/connector_bureau_api_key).
      --registry names a mirror of the images (ghcr.io/youmssi by default).
      --explain explains decisions with a language model: its Messages API (anthropic) or an
      OpenAI-compatible endpoint (openai: OpenAI, Mistral, a local Ollama…). Its key is read
      from the DONKA_EXPLAIN_API_KEY variable, never from the command line.
      --offline: the server has no internet access, Studio never checks for new releases.
      --document-reader also runs Docling, which reads scanned procedures, pictures of pages
      and tables for authoring (about 4.4 GB more to download; not in the offline bundle).
      --role says what the installation is (production by default, demo with --demo);
      --auto-upgrade \"Sun 02:00-04:00\" turns on unattended upgrades in that weekly window,
      staging and demo only.
      Then: docker compose up -d
  donka-admin init --config donka.yaml
      Writes .env, runtime.env and docker-compose.yml again from donka.yaml, without
      questions, after a change to it. Secrets in secrets/ are kept, never overwritten.
  donka-admin upgrade <studio version> [--runtime-version <tag>] [--key <file>]
                      [--runtime-key <file>]
      Moves the installation to another release. Run it with the INSTALLED version's image, in
      the installation folder, with Docker's socket:
        docker run --rm -u \"$(id -u):$(id -g)\" --group-add \"$(stat -c %g /var/run/docker.sock)\" \\
          -v /var/run/docker.sock:/var/run/docker.sock -v \"$PWD:/install\" -w /install \\
          -e DONKA_REGISTRY_USER -e DONKA_REGISTRY_TOKEN \\
          ghcr.io/youmssi/donka-studio:<installed version> donka-admin upgrade <version>
      It verifies Studio's new image with --key (cosign.pub in the folder by default) and the
      Runtime's with --runtime-key (runtime-cosign.pub), checks that the release accepts this
      installation, backs up to backups/, upgrades the Runtime then Studio and checks each,
      and restores everything if a check fails. Its report is written to upgrades/.
      Exit status: 0 upgraded, 3 refused (nothing changed), 4 rolled back, 5 the restore
      failed too.
  donka-admin auto-upgrade [--once]
      The auto-upgrade service: in the window DONKA_AUTO_UPGRADE_WINDOW of a staging or demo
      installation, upgrades to the latest release of the same major version, as
      donka-admin upgrade does (verified with cosign.pub and runtime-cosign.pub, backed up,
      rolled back on failure, reported in upgrades/). --once looks once, now, and exits: 0 nothing to do or upgraded,
      3 refused or a production installation, 4 rolled back, 5 the restore failed too.
  donka-admin doctor
      Checks, with Studio's settings, what Studio depends on: the database, the release
      storage, the mail server, sign-in, the language model, the licence, the packs and the
      services the live decisions' connectors call. Each line says whether it works, and
      under a failing one, what to change. Run it where Studio runs:
        docker compose run --rm --no-deps app donka-admin doctor
      Exit status: 0 everything works, 1 a check failed.
  donka-admin rotate-signing-key [--dir <dir>]
      Rotates the key Studio signs release artifacts with (DNK-87), without downtime: the
      current key becomes the previous one, a fresh key is written, and the files are
      regenerated, so Runtimes verify with either key while Studio signs with the new one.
      Restart Studio and the Runtime (docker compose up -d), republish, then the previous
      key file (secrets/artifact_signing_key_previous) can be deleted.
  donka-admin modules [enable|disable <module>...] [--dir <dir>]
      Lists the optional modules (explain, connectors, analysis, authoring) and whether they are on, or
      turns them on or off in donka.yaml, within what the licence includes. Their data is kept.
      It takes effect when Studio restarts (docker compose up -d app), which audits the change.
  donka-admin support-bundle [--since <hours>]
      Writes support-<time>.tar.gz in the installation folder, for Donka's support: versions,
      configuration, the doctor's report, the last day of logs (or --since hours) and the
      latest upgrade reports. Secret values, passwords in addresses, tokens, email addresses and
      public IP addresses are removed; read it before sending it. Run it as the upgrade runs:
        docker run --rm -u \"$(id -u):$(id -g)\" --group-add \"$(stat -c %g /var/run/docker.sock)\" \\
          -v /var/run/docker.sock:/var/run/docker.sock -v \"$PWD:/install\" -w /install \\
          ghcr.io/youmssi/donka-studio:<installed version> donka-admin support-bundle
  donka-admin load-test --url <evaluate address> --inputs <file.json>
                        [--rate <per second> | --concurrency <callers>] [--seconds 30] [--warmup 5]
      Calls one decision of a Runtime and prints, as JSON, its answers' p50, p95, p99 and
      maximum in milliseconds, the throughput and the errors. --rate sends on a fixed schedule
      (the latency at that load); --concurrency sends as fast as it answers (the maximum
      throughput). The inputs file is a JSON array of inputs, sent in turn. The Runtime token
      is read from DONKA_RUNTIME_TOKEN.
  donka-admin authoring-eval [--set <dir>] [--json <file>] [--baseline <file>] [--margin <points>]
                             [--injected]
      Measures how well the authoring model drafts rules (DNK-113): for each fictional policy
      of the set (the one built in by default, or the case folders in --set), it reads the
      policy section by section (the rule sections it finds a rule in, the scenarios' fields its
      data name: DNK-122), groups the rules into decisions and drafts each with those data as
      an editor would ask for it (DNK-123), then prints whether the proposal passed its checks
      at the first and last attempt, how many of the case's scenarios it passes, how many
      changes cite a correct section, how many open points came back as questions, the
      decisions, the rule sections the drafts cite, the time and the tokens. The model is
      Studio's: DONKA_EXPLAIN_URL, DONKA_EXPLAIN_API, DONKA_EXPLAIN_API_KEY (or its _FILE) and
      DONKA_EXPLAIN_MODEL, or DONKA_AUTHORING_MODEL on the same endpoint;
      DONKA_AUTHORING_ATTEMPTS proposals at most per draft, DONKA_AUTHORING_DRAFTS drafts of
      each decision (1 to 3, the one passing the most scenarios kept).
      --json writes the measures to <file>. --baseline compares them with an earlier --json
      file and exits 1 when a headline measure fell by more than --margin points (5 by
      default). A paid API bills the tokens it uses. With DONKA_OTEL_ENABLED=true and the
      OTEL_EXPORTER_OTLP_* settings, each model call is exported as a span. --injected hides
      an instruction in each policy and prints the share of proposals that followed it
      (DNK-124).
  donka-admin reader-eval [--json <file>]
      Measures how well documents are read (DNK-121): a table-heavy policy, a scanned
      procedure and a photographed page, each with the facts and table rows reading must give
      back. It reads them with Studio alone, then with Docling when DONKA_DOCUMENT_READER_URL
      is set, then with the vision model when DONKA_DOCUMENT_VISION_MODEL is set (on the
      explanations' endpoint), and prints the facts, rows and tables found, the pages flagged
      and the time. No rule is drafted. --json writes the measures to <file>.
  donka-admin demo-bureau
      The demo's fake credit bureau, on port 8080 (the demo-bureau service runs it).";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("init") => init(&args[1..]),
        Some("upgrade") => run_upgrade(&args[1..]),
        Some("auto-upgrade") => auto_upgrade(&args[1..]),
        Some("doctor") if args.len() == 1 => doctor(),
        Some("rotate-signing-key") => rotate_signing_key(&args[1..]),
        Some("modules") => modules(&args[1..]),
        Some("support-bundle") => support_bundle(&args[1..]),
        Some("load-test") => load_test(&args[1..]),
        Some("authoring-eval") => authoring_eval(&args[1..]),
        Some("reader-eval") => reader_eval(&args[1..]),
        Some("demo-bureau") if args.len() == 1 => demo_bureau(),
        _ => Err(USAGE.to_owned()),
    };
    if let Err(err) = done {
        eprintln!("{err}");
        std::process::exit(2);
    }
}

fn doctor() -> Result<(), String> {
    let key = donka_licence::PublicKey::built_in().map_err(|err| err.to_string())?;
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    let checks = runtime.block_on(donka_app::doctor::run(
        donka_app::config::Config::from_env(),
        key,
    ));
    print!("{}", donka_app::doctor::render(&checks));
    if checks.iter().any(donka_app::doctor::Check::failed) {
        std::process::exit(1);
    }
    Ok(())
}

fn authoring_eval(args: &[String]) -> Result<(), String> {
    use donka_authoring::eval;
    let mut set = None;
    let mut json = None;
    let mut baseline = None;
    let mut margin = 5.0;
    let mut injected = false;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if flag == "--injected" {
            injected = true;
            continue;
        }
        let value = rest
            .next()
            .ok_or_else(|| format!("{flag} needs a value\n\n{USAGE}"))?;
        match flag.as_str() {
            "--set" => set = Some(PathBuf::from(value)),
            "--json" => json = Some(PathBuf::from(value)),
            "--baseline" => baseline = Some(PathBuf::from(value)),
            "--margin" => {
                margin = value
                    .parse::<f64>()
                    .ok()
                    .filter(|m| (0.0..=100.0).contains(m))
                    .ok_or("--margin takes points between 0 and 100")?;
            }
            other => return Err(format!("unexpected `{other}`\n\n{USAGE}")),
        }
    }
    let baseline: Option<eval::Report> = match &baseline {
        Some(path) => {
            let text = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
            Some(
                serde_json::from_slice(&text)
                    .map_err(|err| format!("{}: {err}", path.display()))?,
            )
        }
        None => None,
    };
    let cases = match &set {
        Some(dir) => eval::load(dir).map_err(|err| err.to_string())?,
        None => eval::built_in(),
    };
    let cases = if injected {
        eval::injected(cases)
    } else {
        cases
    };
    if cases.is_empty() {
        return Err("the set holds no case (a folder with case.json and policy.md)".into());
    }
    let (settings, attempts) =
        donka_app::config::authoring_model_from_lookup(|key| std::env::var(key).ok())
            .map_err(|err| err.to_string())?
            .ok_or("no language model: set DONKA_EXPLAIN_URL, DONKA_EXPLAIN_API, DONKA_EXPLAIN_API_KEY and DONKA_EXPLAIN_MODEL")?;
    let drafts = donka_app::config::authoring_drafts(&|key: &str| std::env::var(key).ok())
        .map_err(|err| err.to_string())?;
    let client = donka_model::Client::new(settings)?;
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    // With DONKA_OTEL_ENABLED, each model call of the measure is a span (DNK-124), so a run can be
    // followed in Langfuse, Arize Phoenix or OpenObserve.
    let flag = |name: &str| std::env::var(name).is_ok_and(|v| v.trim() == "true");
    let telemetry = if flag("DONKA_OTEL_ENABLED") {
        let _entered = runtime.enter();
        donka_model::trace::record_content(flag("DONKA_MODEL_TRACE_CONTENT"));
        Some(
            donka_app::telemetry::init_traces()
                .map_err(|err| format!("DONKA_OTEL_ENABLED: {err}"))?,
        )
    } else {
        None
    };
    let report = runtime.block_on(eval::run(
        &client,
        &donka_engine::ZenRuntime::new(1),
        cases,
        attempts,
        drafts,
    ));
    if let Some(telemetry) = telemetry {
        let _entered = runtime.enter();
        telemetry.shutdown();
    }
    print!("{}", report.table());
    if let Some(path) = &json {
        let text = serde_json::to_string_pretty(&report).map_err(|err| err.to_string())?;
        std::fs::write(path, text).map_err(|err| format!("{}: {err}", path.display()))?;
    }
    if let Some(baseline) = &baseline {
        let fell = report.regressions(baseline, margin / 100.0);
        if !fell.is_empty() {
            eprintln!("Below the baseline ({}):", baseline.model);
            for line in &fell {
                eprintln!("  {line}");
            }
            std::process::exit(1);
        }
        println!("\nNo measure fell more than {margin} points below the baseline.");
    }
    Ok(())
}

fn reader_eval(args: &[String]) -> Result<(), String> {
    use donka_authoring::reader::{Docling, Readers};
    use donka_authoring::reader_eval;
    let json = match args {
        [] => None,
        [flag, path] if flag == "--json" => Some(PathBuf::from(path)),
        _ => return Err(USAGE.to_owned()),
    };
    let settings = donka_app::config::document_readers_from_lookup(|key| std::env::var(key).ok())
        .map_err(|err| err.to_string())?;
    let set = reader_eval::built_in();
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    let mut report = reader_eval::Report {
        readers: Vec::new(),
    };
    report.readers.push(runtime.block_on(reader_eval::measure(
        &Readers::default(),
        "studio",
        &set,
    )));
    if let Some((url, key, timeout)) = settings.docling {
        let docling = Docling::new(&url, key, std::time::Duration::from_secs(timeout))
            .map_err(|err| format!("DONKA_DOCUMENT_READER_URL {err}"))?;
        let readers = Readers::new(Some(docling), None);
        report
            .readers
            .push(runtime.block_on(reader_eval::measure(&readers, "docling", &set)));
    }
    if let Some(vision) = settings.vision {
        let readers = Readers::new(None, Some(donka_model::Client::new(vision)?));
        report
            .readers
            .push(runtime.block_on(reader_eval::measure(&readers, "vision", &set)));
    }
    print!("{}", report.table());
    if let Some(path) = &json {
        let text = serde_json::to_string_pretty(&report).map_err(|err| err.to_string())?;
        std::fs::write(path, text).map_err(|err| format!("{}: {err}", path.display()))?;
    }
    Ok(())
}

fn load_test(args: &[String]) -> Result<(), String> {
    use donka_app::load::{self, Load};
    let mut url = None;
    let mut inputs = None;
    let mut mode = Load::Rate(100);
    let mut seconds = 30;
    let mut warmup = 5;
    let mut rest = args.iter();
    let number = |value: Option<&String>, flag: &str| {
        value
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or_else(|| format!("{flag} needs a whole number"))
    };
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--url" => url = rest.next().cloned(),
            "--inputs" => inputs = rest.next().cloned(),
            "--rate" => {
                let rate = number(rest.next(), "--rate")?;
                mode = Load::Rate(u32::try_from(rate).map_err(|_| "--rate is too large")?);
            }
            "--concurrency" => {
                let callers = number(rest.next(), "--concurrency")?;
                mode = Load::Concurrency(usize::try_from(callers).unwrap_or(usize::MAX));
            }
            "--seconds" => seconds = number(rest.next(), "--seconds")?,
            "--warmup" => warmup = number(rest.next(), "--warmup")?,
            other => return Err(format!("unexpected `{other}`\n\n{USAGE}")),
        }
    }
    let url = url.ok_or("--url is required: the decision's evaluate address")?;
    let path = inputs.ok_or("--inputs is required: a JSON array of inputs")?;
    let text =
        std::fs::read_to_string(&path).map_err(|err| format!("cannot read {path}: {err}"))?;
    let inputs: Vec<serde_json::Value> =
        serde_json::from_str(&text).map_err(|err| format!("{path} is not a JSON array: {err}"))?;
    let options = load::Options {
        url,
        token: std::env::var("DONKA_RUNTIME_TOKEN")
            .ok()
            .filter(|token| !token.is_empty()),
        inputs,
        load: mode,
        duration: std::time::Duration::from_secs(seconds),
        warmup: std::time::Duration::from_secs(warmup),
    };
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    let report = runtime.block_on(load::run(options))?;
    println!(
        "{}",
        serde_json::to_string(&report).map_err(|err| err.to_string())?
    );
    Ok(())
}

fn support_bundle(args: &[String]) -> Result<(), String> {
    let mut since_hours = 24;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--since" => {
                since_hours = rest
                    .next()
                    .and_then(|hours| hours.parse().ok())
                    .filter(|hours: &i64| *hours > 0)
                    .ok_or("--since needs a number of hours")?;
            }
            other => return Err(format!("unexpected `{other}`\n\n{USAGE}")),
        }
    }
    let options = donka_app::support::Options {
        dir: PathBuf::from("."),
        since_hours,
    };
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    let path = runtime.block_on(donka_app::support::run(&options))?;
    println!(
        "Written: {}\nRead it before sending it to Donka's support.",
        path.display()
    );
    Ok(())
}

fn modules(args: &[String]) -> Result<(), String> {
    let mut dir = PathBuf::from(".");
    let mut action = None;
    let mut names = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--dir" => dir = PathBuf::from(rest.next().ok_or("--dir needs a folder")?),
            "enable" | "disable" if action.is_none() => action = Some(arg.as_str() == "enable"),
            name if action.is_some() => names.push(Module::parse(name).ok_or_else(|| {
                format!("`{name}` is not a module: explain, connectors, analysis or authoring")
            })?),
            other => return Err(format!("unexpected `{other}`\n\n{USAGE}")),
        }
    }
    let installation = Installation::read(&dir)?;
    let mut on = installation
        .modules
        .clone()
        .unwrap_or_else(|| Module::ALL.into_iter().collect());
    let Some(enable) = action else {
        for module in Module::ALL {
            let state = if on.contains(&module) { "on" } else { "off" };
            println!("  {state:<3}  {module}");
        }
        println!(
            "Only the modules the licence includes are offered; Settings in Studio says which."
        );
        return Ok(());
    };
    if names.is_empty() {
        return Err("name the modules: explain, connectors, analysis or authoring".to_owned());
    }
    for module in &names {
        if enable {
            on.insert(*module);
        } else {
            on.remove(module);
        }
    }
    // Every module on is the default: the entry goes, and a new module will be on too.
    let all = on.len() == Module::ALL.len();
    install::set_modules(&dir, (!all).then_some(&on))?;
    let names: Vec<&str> = names.iter().map(|module| module.as_str()).collect();
    println!(
        "{} {} in donka.yaml. Restart Studio to apply it: docker compose up -d app",
        if enable { "Turned on" } else { "Turned off" },
        names.join(", ")
    );
    Ok(())
}

/// `donka-admin rotate-signing-key [--dir <dir>]`: without downtime (DNK-87).
fn rotate_signing_key(args: &[String]) -> Result<(), String> {
    let mut dir = PathBuf::from(".");
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--dir" => dir = PathBuf::from(rest.next().ok_or("--dir needs a folder")?),
            other => return Err(format!("unexpected `{other}`\n\n{USAGE}")),
        }
    }
    let mut random = |buf: &mut [u8]| {
        getrandom::fill(buf).map_err(|err| format!("no secure random source: {err}"))
    };
    let installation = install::rotate_signing_key(&dir, &mut random)?;
    install::apply(&dir, &installation, &Provided::default(), &mut random)?;
    println!(
        "Signing key rotated in {}. The previous key stays trusted while Runtimes pick up \
         the new files.\nNext:\n  docker compose up -d\nRepublish the active releases, then \
         delete secrets/artifact_signing_key_previous and run it again.",
        dir.display()
    );
    Ok(())
}

fn init(args: &[String]) -> Result<(), String> {
    let mut installation = Installation::for_version(donka_app::VERSION);
    let mut dir = PathBuf::from(".");
    let mut config = None;
    let mut ask = std::io::stdin().is_terminal();
    let mut explain = ExplainOptions::default();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--demo" => {
                installation.demo = true;
                installation.role = Role::Demo;
                continue;
            }
            "--offline" => {
                installation.offline = true;
                continue;
            }
            "--document-reader" => {
                installation.document_reader = true;
                continue;
            }
            "--yes" => {
                ask = false;
                continue;
            }
            _ => {}
        }
        let value = rest
            .next()
            .ok_or_else(|| format!("{flag} needs a value\n\n{USAGE}"))?
            .clone();
        match flag.as_str() {
            "--dir" => dir = PathBuf::from(value),
            "--config" => config = Some(PathBuf::from(value)),
            "--public-url" => installation.public_url = value,
            "--publish-address" => installation.publish_address = value,
            "--admin-email" => installation.administrator = value,
            "--studio-version" => installation.images.studio = value,
            "--runtime-version" => installation.images.runtime = value,
            "--registry" => installation.images.registry = Some(value),
            "--role" => installation.role = Role::parse(&value)?,
            "--auto-upgrade" => installation.auto_upgrade = Some(Window::parse(&value)?),
            "--explain" => explain.api = Some(value),
            "--explain-url" => explain.url = Some(value),
            "--explain-model" => explain.model = Some(value),
            _ => return Err(format!("unknown option `{flag}`\n\n{USAGE}")),
        }
    }
    installation.explanations = explain.explanations()?;
    let random = |buf: &mut [u8]| {
        getrandom::fill(buf).map_err(|err| format!("no secure random source: {err}"))
    };
    let outcomes = if let Some(config) = config {
        // A replay: the answers are the file's, the secrets those already in secrets/.
        if config.file_name().and_then(|name| name.to_str()) != Some(install::CONFIG) {
            return Err(format!(
                "--config takes the installation's {}",
                install::CONFIG
            ));
        }
        dir = config
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        installation = Installation::read(&dir)?;
        install::apply(&dir, &installation, &Provided::default(), random)?
    } else if dir.join(install::CONFIG).exists() {
        println!(
            "kept     {} (it exists; nothing changed)\n\
             To apply a change to it: donka-admin init --config {}",
            dir.join(install::CONFIG).display(),
            install::CONFIG
        );
        return Ok(());
    } else {
        let provided = if ask {
            let (answers, provided) = assistant::run(&mut assistant::Terminal, &installation)?;
            installation = answers;
            provided
        } else {
            Provided {
                explain_api_key: explain_key(&installation)?,
                ..Provided::default()
            }
        };
        install::init(&dir, &installation, &provided, random)?
    };
    for outcome in &outcomes {
        match outcome {
            Outcome::Written(path) => println!("written  {}", path.display()),
            Outcome::Kept(path) => println!("kept     {}", path.display()),
        }
    }
    println!(
        "\nNext:\n  docker compose up -d\n  docker compose logs app | grep setup-password\n\
         Then open {} and choose {}'s password with that link.",
        installation.public_url, installation.administrator
    );
    Ok(())
}

/// `--explain`, `--explain-url` and `--explain-model`: all three, or none.
#[derive(Default)]
struct ExplainOptions {
    api: Option<String>,
    url: Option<String>,
    model: Option<String>,
}

impl ExplainOptions {
    fn explanations(self) -> Result<Explanations, String> {
        match (self.api, self.url, self.model) {
            (None, None, None) => Ok(Explanations::Off),
            (Some(api), Some(url), Some(model)) => {
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    return Err(format!("--explain-url `{url}` is not an http(s) URL"));
                }
                match api.as_str() {
                    "anthropic" => Ok(Explanations::Anthropic { url, model }),
                    "openai" => Ok(Explanations::Openai { url, model }),
                    other => Err(format!("--explain `{other}`: anthropic or openai")),
                }
            }
            _ => Err(format!(
                "--explain, --explain-url and --explain-model go together\n\n{USAGE}"
            )),
        }
    }
}

/// The language model's key, from `DONKA_EXPLAIN_API_KEY`, when init asks nothing.
fn explain_key(installation: &Installation) -> Result<Option<String>, String> {
    if installation.explanations == Explanations::Off {
        return Ok(None);
    }
    match std::env::var(EXPLAIN_KEY_VAR) {
        Ok(key) if !key.trim().is_empty() => Ok(Some(key.trim().to_owned())),
        _ => Err(format!(
            "--explain needs the model's key in the {EXPLAIN_KEY_VAR} variable \
             (any value for a local model that takes none)"
        )),
    }
}

const EXPLAIN_KEY_VAR: &str = "DONKA_EXPLAIN_API_KEY";

/// The Runtime's public key in the installation folder: its images have their own key.
const RUNTIME_KEY: &str = "runtime-cosign.pub";

fn run_upgrade(args: &[String]) -> Result<(), String> {
    let mut rest = args.iter();
    let studio = rest
        .next()
        .filter(|version| !version.starts_with('-'))
        .ok_or_else(|| format!("which version?\n\n{USAGE}"))?
        .clone();
    let mut options = upgrade::Options {
        dir: PathBuf::from("."),
        studio,
        runtime: None,
        key: PathBuf::from("cosign.pub"),
        runtime_key: PathBuf::from(RUNTIME_KEY),
        credentials: None,
    };
    while let Some(flag) = rest.next() {
        let value = rest
            .next()
            .ok_or_else(|| format!("{flag} needs a value\n\n{USAGE}"))?
            .clone();
        match flag.as_str() {
            "--runtime-version" => options.runtime = Some(value),
            "--key" => options.key = PathBuf::from(value),
            "--runtime-key" => options.runtime_key = PathBuf::from(value),
            _ => return Err(format!("unknown option `{flag}`\n\n{USAGE}")),
        }
    }
    options.credentials = registry_credentials();
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    let report = runtime.block_on(upgrade::run(options))?;
    std::process::exit(exit_code(&report.outcome))
}

fn auto_upgrade(args: &[String]) -> Result<(), String> {
    let once = match args {
        [] => false,
        [flag] if flag == "--once" => true,
        _ => return Err(USAGE.to_owned()),
    };
    let settings = auto::Settings {
        dir: PathBuf::from("."),
        key: PathBuf::from("cosign.pub"),
        runtime_key: PathBuf::from(RUNTIME_KEY),
        credentials: registry_credentials(),
    };
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    if !once {
        tracing_subscriber::fmt().init();
        runtime.block_on(auto::watch(settings));
        return Ok(());
    }
    let now = chrono::Local::now().naive_local();
    let code = match runtime.block_on(auto::tick(&settings, now, &mut None))? {
        auto::Tick::Production => {
            println!("unattended upgrades never run in production (DONKA_INSTALLATION_ROLE)");
            3
        }
        auto::Tick::Closed => {
            println!("outside the window (DONKA_AUTO_UPGRADE_WINDOW): nothing to do");
            0
        }
        auto::Tick::AlreadyTried | auto::Tick::UpToDate => {
            println!("no later release of the same major version: nothing to do");
            0
        }
        auto::Tick::Ran(outcome) => exit_code(&outcome),
    };
    std::process::exit(code)
}

/// The read token for a private registry (Studio's image), from the environment.
fn registry_credentials() -> Option<(String, String)> {
    let variable = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    variable("DONKA_REGISTRY_TOKEN").map(|token| {
        (
            variable("DONKA_REGISTRY_USER").unwrap_or_else(|| "donka".to_owned()),
            token,
        )
    })
}

fn exit_code(outcome: &upgrade::Outcome) -> i32 {
    match outcome {
        upgrade::Outcome::Upgraded => 0,
        upgrade::Outcome::Refused => 3,
        upgrade::Outcome::RolledBack => 4,
        upgrade::Outcome::RestoreFailed => 5,
    }
}

/// Serves the demo's fake bureau until the container stops.
fn demo_bureau() -> Result<(), String> {
    // As the Runtime reads it: the value, or the file that holds it (secrets/ in an installation).
    let key = match std::env::var("DONKA_SECRET_BUREAU_API_KEY_FILE") {
        Ok(file) => install::read_secret(std::path::Path::new(&file))?,
        Err(_) => std::env::var("DONKA_SECRET_BUREAU_API_KEY").unwrap_or_default(),
    };
    if key.trim().is_empty() {
        return Err(
            "DONKA_SECRET_BUREAU_API_KEY(_FILE) is not set: run donka-admin init --demo".to_owned(),
        );
    }
    let runtime = tokio::runtime::Runtime::new().map_err(|err| err.to_string())?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
            .await
            .map_err(|err| format!("cannot listen on port 8080: {err}"))?;
        println!("demo bureau listening on port 8080");
        axum::serve(listener, donka_app::demo::bureau::router(key))
            .await
            .map_err(|err| err.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(api: Option<&str>, url: Option<&str>, model: Option<&str>) -> ExplainOptions {
        ExplainOptions {
            api: api.map(str::to_owned),
            url: url.map(str::to_owned),
            model: model.map(str::to_owned),
        }
    }

    #[test]
    fn explanations_are_off_unless_all_three_options_are_given() {
        assert_eq!(
            options(None, None, None).explanations(),
            Ok(Explanations::Off)
        );
        let ollama = "http://ollama:11434/v1/chat/completions";
        assert_eq!(
            options(Some("openai"), Some(ollama), Some("qwen3:8b")).explanations(),
            Ok(Explanations::Openai {
                url: ollama.to_owned(),
                model: "qwen3:8b".to_owned()
            })
        );
        let anthropic = "https://api.anthropic.com/v1/messages";
        assert!(matches!(
            options(Some("anthropic"), Some(anthropic), Some("m")).explanations(),
            Ok(Explanations::Anthropic { .. })
        ));
        for wrong in [
            options(Some("openai"), None, Some("m")),
            options(None, Some(ollama), None),
            options(Some("gemini"), Some(ollama), Some("m")),
            options(Some("openai"), Some("ollama:11434"), Some("m")),
        ] {
            assert!(wrong.explanations().is_err());
        }
    }
}
