use rasp_java::lint::checkstyle;

#[cfg(test)]
fn accepts(rule: &str, template: &str, column: usize) -> bool {
    let source = template.replace("@@", &" ".repeat(column));
    let findings = checkstyle::check("A.java", &source).expect(&source);
    !findings.iter().any(|finding| finding.rule == rule)
}

#[track_caller]
#[cfg(test)]
fn compare(rule: &str, cases: &str, columns: usize) {
    let mut wrong = Vec::new();
    for case in cases.split("# ").filter(|case| !case.is_empty()) {
        let (expected, template) = case.split_once('\n').expect(case);
        let accepted: Vec<_> = (0..columns)
            .filter(|column| accepts(rule, template, *column))
            .map(|column| column.to_string())
            .collect();
        let accepted = if accepted.is_empty() {
            "none".to_owned()
        } else {
            accepted.join(" ")
        };
        if accepted != expected {
            wrong.push(format!("{template}expected {expected}, found {accepted}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn comments_in_every_column() {
    let cases = include_str!("comment_columns.txt");
    compare("CommentsIndentation", cases, 12);
}

#[test]
fn wrapped_tokens_in_every_column() {
    let cases = include_str!("token_columns.txt");
    compare("Indentation", cases, 10);
}

#[test]
fn wrapped_operators() {
    let cases = include_str!("operator_columns.txt");
    compare("OperatorWrapNL", cases, 2);
}

#[test]
fn wrapped_type_arguments() {
    let cases = include_str!("generic_columns.txt");
    compare("GenericWhitespace", cases, 5);
}
