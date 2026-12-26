use super::*;

#[test]
fn cells_are_quoted_and_formulas_neutralized() {
    assert_eq!(csv_cell("plain"), "\"plain\"");
    assert_eq!(csv_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
    assert_eq!(csv_cell("-1+1"), "\"'-1+1\"");
    assert_eq!(csv_cell("@SUM(A1)"), "\"'@SUM(A1)\"");
}
