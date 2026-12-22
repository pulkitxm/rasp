use fancy_regex::{Regex, escape};

use super::Rule;
use crate::lint::file::{Comment, File};
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{TokenKind, TriviaPiece};

pub const RULE: Rule = Rule::warning("file_header", check).opt_in();

const REASON: &str = "Header comments should be consistent with project patterns";
const DEFAULT: &str = r"(?i)\bCopyright\b";
const FILE_NAME: &str = "SWIFTLINT_CURRENT_FILENAME";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let required = pattern(file, options, "required");
    let forbidden = pattern(file, options, "forbidden");
    let forbidden = match (&required, forbidden) {
        (None, None) => Regex::new(DEFAULT).ok(),
        (_, forbidden) => forbidden,
    };
    let Some((start, header)) = header(file) else {
        if required.is_some() && !file.source.starts_with("#!") {
            report.at(0, REASON);
        }
        return;
    };
    let header = format!("{header}\n");
    let header = header.as_str();
    if let Some(Ok(Some(found))) = forbidden.map(|pattern| pattern.find(header)) {
        report.at(start + found.start(), REASON);
    }
    if required.is_some_and(|pattern| !pattern.is_match(header).unwrap_or(true)) {
        report.at(start, REASON);
    }
}

fn pattern(file: &File<'_>, options: &Options, kind: &str) -> Option<Regex> {
    let name = file.path.file_name().unwrap_or_default().to_string_lossy();
    let pattern = match options.string(&format!("{kind}_string")) {
        Some(text) => escape(&text.replace(FILE_NAME, &name)).into_owned(),
        None => options
            .string(&format!("{kind}_pattern"))?
            .replace(FILE_NAME, &escape(&name)),
    };
    let is_empty = pattern.is_empty();
    Regex::new(&format!("(?ms){pattern}"))
        .ok()
        .filter(|_| !is_empty)
}

fn header<'a>(file: &File<'a>) -> Option<(usize, &'a str)> {
    let code = file
        .tokens
        .iter()
        .find(|token| token.token_kind() != TokenKind::Shebang)?
        .start_position();
    let mut comments = file
        .comments
        .iter()
        .take_while(|comment| comment.start < code && !is_documentation(comment))
        .filter(|comment| !comment.text.contains("swiftlint:"));
    let first = comments.next()?;
    let last = comments.last().unwrap_or(first);
    let text = file.source.get(first.start..last.start + last.text.len())?;
    Some((first.start, text))
}

const fn is_documentation(comment: &Comment<'_>) -> bool {
    matches!(
        comment.piece,
        TriviaPiece::DocBlockComment(_) | TriviaPiece::DocLineComment(_)
    )
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "file_header";

    #[test]
    fn a_missing_header_is_reported_at_the_start() {
        let options = "{required_string: 'a.b'}";
        assert_marked(RULE, options, "↓\n/// a.b\nc()");
        assert_marked(RULE, options, "\n↓// acb\n/* d */ c()");
        assert_marked(RULE, options, "// swiftlint:disable a.b\n↓// c\n");
        assert_marked(RULE, options, "/* d */ // a.b\nc()");
    }

    #[test]
    fn a_header_ends_with_a_line_break() {
        let options = "\n    required_string: |\n      // a\n      // b\n";
        assert_marked(RULE, options, "// a\n// b\nc()");
        assert_marked(RULE, options, "// a\n// b");
        assert_marked(RULE, options, "↓// a\n\n// b\nc()");
        assert_marked(RULE, r"{required_pattern: '^/\* a \*/\n\z'}", "/* a */ c()");
    }

    #[test]
    fn patterns_can_name_the_file() {
        let options = "{required_pattern: '^// SWIFTLINT_CURRENT_FILENAME$'}";
        assert_marked(RULE, options, "//\n// marked.swift\n//");
        assert_marked(RULE, options, "↓// markedXswift\n");
        let options = "{forbidden_string: SWIFTLINT_CURRENT_FILENAME, required_string: x}";
        assert_marked(RULE, options, "↓// é ↓marked.swift");
    }
}
