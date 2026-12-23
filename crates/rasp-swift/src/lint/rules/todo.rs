use super::Rule;
use crate::characters::characters;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::patterns::compiled;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("todo", check);

const KEYWORDS: [&str; 2] = ["TODO", "FIXME"];
const MAX_MESSAGE_LENGTH: usize = 30;

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let keywords = options
        .names("only", &["TODO", "FIXME"])
        .filter(|only| only.iter().all(|name| KEYWORDS.contains(&name.as_str())))
        .unwrap_or_else(|| KEYWORDS.map(str::to_owned).to_vec());
    if keywords.is_empty() {
        return;
    }
    let Some(regex) = compiled(&format!(r"\b(?:{})(?::|\b)", keywords.join("|"))) else {
        return;
    };
    for comment in &file.comments {
        for found in regex.find_iter(comment.text) {
            let kind = if found.as_str().starts_with("FIXME") {
                "FIXMEs"
            } else {
                "TODOs"
            };
            let rest = &comment.text[found.end()..];
            let message = message(rest.lines().next().unwrap_or_default().trim());
            report.at(
                comment.start + found.start(),
                format!("{kind} should be resolved{message}"),
            );
        }
    }
}

fn message(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let length = characters(text)
        .take(MAX_MESSAGE_LENGTH)
        .map(str::len)
        .sum();
    let ellipsis = if length < text.len() { "..." } else { "" };
    format!(" ({}{ellipsis})", &text[..length])
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::linted;

    fn reasons(options: &str, source: &str) -> Vec<String> {
        linted("todo", options, source)
            .into_iter()
            .map(|violation| violation.reason)
            .collect()
    }

    #[test]
    fn long_messages_are_cut_after_thirty_characters() {
        let characters = "\u{e9}".repeat(30);
        let source = format!("// TODO: {characters}\n// TODO: {characters}a");
        assert_eq!(
            reasons("", &source),
            [
                format!("TODOs should be resolved ({characters})"),
                format!("TODOs should be resolved ({characters}...)"),
            ]
        );
    }

    #[test]
    fn an_empty_list_of_keywords_finds_nothing() {
        assert!(reasons("only: []", "// TODO: a").is_empty());
        assert_eq!(reasons("only: FIXME", "// TODO: a FIXME").len(), 1);
    }
}
