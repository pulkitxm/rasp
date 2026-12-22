use rasp_java::lint::checkstyle;

const COLUMNS: usize = 12;

fn accepts(template: &str, column: usize) -> bool {
    let comment = format!("{}//", " ".repeat(column));
    let source = template
        .replace("@@//", &comment)
        .replace("@@/*", &comment.replace("//", "/*"));
    let findings = checkstyle::check("A.java", &source).expect(&source);
    !findings
        .iter()
        .any(|finding| finding.rule == "CommentsIndentation")
}

#[test]
fn comments_are_accepted_in_the_columns_checkstyle_accepts() {
    let cases = include_str!("comment_columns.txt");
    let mut wrong = Vec::new();
    for case in cases.split("== ").filter(|case| !case.is_empty()) {
        let (expected, template) = case.split_once('\n').expect(case);
        let accepted: Vec<_> = (0..COLUMNS)
            .filter(|column| accepts(template, *column))
            .map(|column| column.to_string())
            .collect();
        let accepted = accepted.join(" ");
        let accepted = if accepted.is_empty() {
            "none".to_owned()
        } else {
            accepted
        };
        if accepted != expected {
            wrong.push(format!("{template}expected {expected}, found {accepted}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
