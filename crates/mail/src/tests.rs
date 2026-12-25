use super::*;

#[test]
fn emails_are_signed_with_the_organisation_when_there_is_one() {
    let email = Email {
        to: "ada@bank.example".into(),
        subject: "Hello".into(),
        text: "Body.\n\n".into(),
    };
    assert_eq!(email.clone().signed(None), email);
    assert_eq!(
        email.signed(Some("Microfinance SA")).text,
        "Body.\n— Donka Studio · Microfinance SA\n"
    );
}

#[tokio::test]
async fn accepts_the_three_connection_styles() {
    for url in [
        "smtp://localhost:1025",
        "smtp://user:pass@mail.bank.example:587?tls=required",
        "smtps://user:pass@mail.bank.example",
    ] {
        assert!(
            SmtpMailer::new(url, "Donka <donka@bank.example>").is_ok(),
            "{url}"
        );
    }
}

#[test]
fn only_transport_trouble_is_worth_retrying() {
    assert!(!MailError::Send("timed out".into()).is_permanent());
    assert!(MailError::Rejected("550".into()).is_permanent());
    assert!(MailError::InvalidEmail("no @".into()).is_permanent());
}

#[tokio::test]
async fn rejects_bad_settings_without_echoing_credentials() {
    let Err(MailError::InvalidSettings(message)) =
        SmtpMailer::new("http://user:hunter2@host", "donka@bank.example")
    else {
        panic!("expected invalid settings");
    };
    assert!(!message.contains("hunter2"));
    assert!(matches!(
        SmtpMailer::new("smtp://localhost:1025", "not an address"),
        Err(MailError::InvalidSettings(_))
    ));
}
