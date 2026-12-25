use std::sync::LazyLock;

use regex::Regex;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::TriviaPiece;

pub const RULE: Rule = Rule::warning("mark", check);

const REASON: &str =
    "MARK comment should be in valid format. e.g. '// MARK: ...' or '// MARK: - ...'";

static MARK: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^///? *(?:MARK[^\s:]|MARK|[Mm]ark) *:? *(- *)?").ok());
static VALID: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^(?:// MARK:(?: -+ (?:[^ ].*)?| -+| [^ -]+ ?(?:[^ ].*)?)?$|///? +[Mm]ark[^:])")
        .ok()
});
static LONGER_WORD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^///? *(?:MARK\p{Alphabetic}{2}|[Mm]ark\p{Alphabetic})").ok());

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for token in &file.tokens {
        let mut start = token.position();
        for piece in token.raw_token().leading {
            if let TriviaPiece::LineComment(text) | TriviaPiece::DocLineComment(text) = piece {
                check_comment(text, start, report);
            }
            start += piece.byte_len();
        }
    }
}

fn check_comment(text: &str, start: usize, report: &mut Report<'_, '_>) {
    let Some(mark) = MARK.as_ref().and_then(|mark| mark.captures(text)) else {
        return;
    };
    if matches(&VALID, text) {
        return;
    }
    report.at(start, REASON);
    let rest = mark.get(0).and_then(|found| text.get(found.end()..));
    if let Some(rest) = rest
        && !matches(&LONGER_WORD, text)
    {
        let hyphen = if mark.get(1).is_some() { "- " } else { "" };
        let mut fixed = format!("// MARK: {hyphen}{rest}");
        if !text.ends_with(' ') && fixed.ends_with(' ') {
            fixed.pop();
        }
        report.edit(start, start..start + text.len(), fixed);
    }
}

fn matches(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::{findings, fixed};

    #[test]
    fn longer_words_are_not_cut() {
        for source in ["//markdown a", "// MARKDOWN a", "// MARKER"] {
            assert_eq!(findings("mark", "", source), ["1:1"]);
            assert_eq!(fixed("mark", "", source), source);
        }
        assert_eq!(fixed("mark", "", "// MARKS: a"), "// MARK: a");
    }

    #[test]
    fn spaces_and_hyphens_are_normalized() {
        for (source, expected) in [
            ("///  MARK  :-a", "// MARK: - a"),
            ("//MARK:", "// MARK:"),
            ("//MARK:- ", "// MARK: - "),
            ("// MARK: --  a", "// MARK: - -  a"),
        ] {
            assert_eq!(fixed("mark", "", source), expected);
        }
    }
}
