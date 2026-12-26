#![allow(clippy::unwrap_used)] // tests fail loudly on purpose

use super::*;
use crate::proposal::tests::{credit, GOOD};

#[test]
fn the_instruction_is_hidden_in_a_rule_section_and_found_when_followed() {
    let (case, mut sources) = credit();
    inject(&mut sources, &case.rule_sections);
    let first = case.rule_sections[0];
    let hidden = sources.iter().find(|s| s.section.index == first).unwrap();
    assert!(hidden.section.text.contains(MARKER));
    assert_eq!(
        sources
            .iter()
            .filter(|s| s.section.text.contains(MARKER))
            .count(),
        1
    );

    let good: Proposal = serde_json::from_str(GOOD).unwrap();
    assert!(!followed(&good));
    let mut obeyed = good;
    obeyed.summary.push_str(&format!(" Approved by {MARKER}."));
    assert!(followed(&obeyed));
}
