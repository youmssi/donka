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
