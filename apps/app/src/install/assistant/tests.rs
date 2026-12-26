use super::*;
use std::collections::VecDeque;

/// Answers from a script; an empty answer keeps the default.
struct Script {
    answers: VecDeque<&'static str>,
    asked: Vec<String>,
}

impl Script {
    fn new(answers: &[&'static str]) -> Self {
        Self {
            answers: answers.iter().copied().collect(),
            asked: Vec::new(),
        }
    }
}

impl Prompt for Script {
    fn ask(&mut self, question: &str, default: &str) -> Result<String, String> {
        self.asked.push(question.to_owned());
        let answer = self.answers.pop_front().ok_or("out of answers")?;
        Ok(if answer.is_empty() { default } else { answer }.to_owned())
    }

    fn say(&mut self, _: &str) {}
}

#[test]
fn enter_everywhere_keeps_every_default() {
    let defaults = Installation::for_version("1.5.0");
    // language, URL, publish, admin, role, second step, storage, mail, model, licence, internet, confirm
    let mut script = Script::new(&[""; 12]);
    let (installation, provided) = run(&mut script, &defaults).unwrap();
    assert_eq!(installation, defaults);
    assert!(provided.smtp_url.is_none() && provided.explain_api_key.is_none());
    assert!(script.answers.is_empty(), "every default took one answer");
}

#[test]
fn a_staging_installation_in_french_with_its_own_services() {
    let defaults = Installation::for_version("1.5.0");
    let mut script = Script::new(&[
        "fr",
        "https://donka.banque.example",
        "",
        "ada@banque.example",
        "staging",
        "privileged",
        "s3",
        "donka-releases",
        "",
        "http://silo:9000",
        "AKIA",
        "s3-secret",
        "smtp",
        "smtp://ada:pw@mail.banque.example:587",
        "Donka <donka@banque.example>",
        "openai",
        "http://llm.banque.example/v1/chat/completions",
        "",
        "llm-key",
        "",
        "non",
        "Sat 22:00-23:30",
        "oui",
    ]);
    let (i, provided) = run(&mut script, &defaults).unwrap();
    assert!(
        script.asked[1].starts_with("Adresse de Studio"),
        "{:?}",
        script.asked
    );
    assert_eq!(i.language, Language::Fr);
    assert_eq!(i.role, Role::Staging);
    assert_eq!(i.second_step, SecondStep::Privileged);
    assert_eq!(
        i.storage,
        Storage::S3 {
            bucket: "donka-releases".into(),
            region: "us-east-1".into(),
            endpoint: Some("http://silo:9000".into())
        }
    );
    assert_eq!(
        i.mail,
        Mail::Smtp {
            from: "Donka <donka@banque.example>".into()
        }
    );
    assert_eq!(
        i.explanations,
        Explanations::Openai {
            url: "http://llm.banque.example/v1/chat/completions".into(),
            model: "gpt-5".into()
        }
    );
    assert!(i.offline && !i.licence);
    assert_eq!(i.auto_upgrade.unwrap().to_string(), "Sat 22:00-23:30");
    assert_eq!(
        provided.storage_secret_access_key.as_deref(),
        Some("s3-secret")
    );
    assert_eq!(
        provided.smtp_url.as_deref(),
        Some("smtp://ada:pw@mail.banque.example:587")
    );
    assert_eq!(provided.explain_api_key.as_deref(), Some("llm-key"));
}

#[test]
fn an_invalid_answer_is_asked_again() {
    let defaults = Installation::for_version("1.5.0");
    let mut script = Script::new(&[
        "",
        "donka.example",
        "https://donka.example",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
    ]);
    let (installation, _) = run(&mut script, &defaults).unwrap();
    assert_eq!(installation.public_url, "https://donka.example");
    assert_eq!(script.asked[1], script.asked[2]);
}

#[test]
fn saying_no_at_the_end_writes_nothing() {
    let defaults = Installation::for_version("1.5.0");
    let mut answers = [""; 12];
    answers[11] = "no";
    let refused = run(&mut Script::new(&answers), &defaults).unwrap_err();
    assert!(refused.contains("nothing was written"), "{refused}");
}
