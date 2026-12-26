use rasp_java::{Options, format_once};

const NAMES: [&str; 4] = ["Aa", "Bb", "Cc", "Dd"];

fn text(escaped: &str) -> String {
    let mut out = String::new();
    let mut chars = escaped.chars();
    while let Some(c) = chars.next() {
        out.push(match (c, c == '\\') {
            (_, true) => match chars.next().unwrap() {
                'n' => '\n',
                't' => '\t',
                other => other,
            },
            (c, false) => c,
        });
    }
    out + "\nend"
}

fn comment(text: &str, open: &str, prefix: &str, close: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| match line {
            "" => prefix.to_owned(),
            _ => format!("{prefix} {line}"),
        })
        .collect();
    format!("{open}{}\n{close}", lines.join("\n"))
}

fn kept_imports(comment: &str) -> String {
    let imports: String = NAMES
        .iter()
        .map(|name| format!("import q.{name};\n"))
        .collect();
    let source = format!("package p;\n\n{imports}\n{comment}class T {{}}\n");
    let formatted = format_once(&source, &Options::default()).unwrap();
    let kept: Vec<&str> = formatted
        .lines()
        .filter_map(|line| line.strip_prefix("import q."))
        .map(|line| line.trim_end_matches(';'))
        .collect();
    if kept.is_empty() {
        "-".to_owned()
    } else {
        kept.join(" ")
    }
}

#[test]
fn keeps_the_imports_that_google_java_format_keeps_for_doc_comments() {
    let cases = include_str!("doc_references.tsv");
    assert!(cases.lines().count() > 250);
    for case in cases.lines() {
        let [block, markdown, escaped] = case.splitn(3, '\t').collect::<Vec<_>>()[..] else {
            panic!("{case}");
        };
        let text = text(escaped);
        let in_block = comment(&text, "/**\n", " *", " */\n");
        assert_eq!(kept_imports(&in_block), block, "{in_block}");
        let in_markdown = comment(&text, "", "///", "");
        assert_eq!(kept_imports(&in_markdown), markdown, "{in_markdown}");
    }
}
