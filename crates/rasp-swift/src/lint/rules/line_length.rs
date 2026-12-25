use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use super::Rule;
use crate::characters::character_count;
use crate::lint::code_lines::lines_with_code;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::patterns::{Pattern, compiled};
use crate::lint::report::Report;
use crate::syntax::{
    ExpressionSegmentSyntax, FunctionDeclSyntax, InitializerDeclSyntax, MacroDeclSyntax,
    RegexLiteralExprSyntax, StringLiteralExprSyntax, SubscriptDeclSyntax, Syntax, TokenKind,
    TokenSyntax,
};

pub const RULE: Rule = Rule::warning("line_length", check);

static URL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let start = r"(?:[a-z][\w-]+:(?:/{1,3}|[a-z0-9%])|www\d{0,3}\.|[a-z0-9.\-]+\.[a-z]{2,4}/)";
    let parentheses = r"\((?:[^\s()<>]+|\([^\s()<>]+\))*\)";
    let last = r#"[^\s`!()\[\]{};:'".,<>?«»“”‘’]"#;
    Regex::new(&format!(
        r"(?i)\b{start}(?:[^\s()<>]+|{parentheses})+(?:{parentheses}|{last})"
    ))
    .ok()
});
static COLOR_LITERAL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"#colorLiteral\([^)]*\)").ok());
static IMAGE_LITERAL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"#imageLiteral\([^)]*\)").ok());

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(120, Some(200));
    let ignores_urls = options.bool("ignores_urls", false);
    let excluded = excluded_patterns(options);
    let kinds = IgnoredKinds::new(options);
    let mut ignored = None;
    for line in &file.lines {
        if levels.severity_above(line.text.len()).is_none() || is_shebang(line.number, line.text) {
            continue;
        }
        let length = character_count(&stripped(line.text, ignores_urls));
        let Some((severity, limit)) = levels.severity_above(length) else {
            continue;
        };
        let ignored = ignored.get_or_insert_with(|| ignored_lines(file, &kinds));
        if ignored.get(line.number) == Some(&true)
            || excluded.iter().any(|regex| regex.is_match(line.text))
        {
            continue;
        }
        report.at_with(
            line.start,
            severity,
            format!(
                "Line should be {limit} characters or less; currently it has {length} characters"
            ),
        );
    }
}

struct IgnoredKinds {
    comments: bool,
    function_declarations: bool,
    interpolated_strings: bool,
    multiline_strings: bool,
    regex_literals: bool,
}

impl IgnoredKinds {
    fn new(options: &Options) -> Self {
        Self {
            comments: options.bool("ignores_comments", false),
            function_declarations: options.bool("ignores_function_declarations", false),
            interpolated_strings: options.bool("ignores_interpolated_strings", false),
            multiline_strings: options.bool("ignores_multiline_strings", false),
            regex_literals: options.bool("ignores_regex_literals", false),
        }
    }
}

fn is_shebang(number: usize, text: &str) -> bool {
    number == 1 && text.starts_with("#!")
}

fn excluded_patterns(options: &Options) -> Vec<Pattern> {
    options
        .strings("excluded_lines_patterns")
        .unwrap_or_default()
        .iter()
        .filter_map(|pattern| compiled(pattern))
        .collect()
}

fn stripped(line: &str, ignores_urls: bool) -> Cow<'_, str> {
    let mut line = Cow::Borrowed(line);
    if ignores_urls {
        line = replaced(line, URL.as_ref(), "");
    }
    line = replaced(line, COLOR_LITERAL.as_ref(), "#");
    replaced(line, IMAGE_LITERAL.as_ref(), "#")
}

fn replaced<'a>(line: Cow<'a, str>, regex: Option<&Regex>, replacement: &str) -> Cow<'a, str> {
    match regex.filter(|regex| regex.is_match(&line)) {
        Some(regex) => Cow::Owned(regex.replace_all(&line, replacement).into_owned()),
        None => line,
    }
}

fn ignored_lines(file: &File<'_>, kinds: &IgnoredKinds) -> Vec<bool> {
    let mut ignored = IgnoredLines::new(file);
    if kinds.comments {
        ignored.add_comments();
    }
    if kinds.function_declarations {
        ignored.add_function_declarations();
    }
    if kinds.interpolated_strings {
        for segment in file.nodes::<ExpressionSegmentSyntax<'_>>() {
            ignored.add_node(*segment);
        }
    }
    if kinds.multiline_strings {
        for string in file.nodes::<StringLiteralExprSyntax<'_>>() {
            if string.opening_quote().token_kind() == TokenKind::MultilineStringQuote {
                ignored.add_node(*string);
            }
        }
    }
    if kinds.regex_literals {
        for literal in file.nodes::<RegexLiteralExprSyntax<'_>>() {
            ignored.add_node(*literal);
        }
    }
    ignored.lines
}

struct IgnoredLines<'f, 'a> {
    file: &'f File<'a>,
    lines: Vec<bool>,
}

impl<'f, 'a> IgnoredLines<'f, 'a> {
    fn new(file: &'f File<'a>) -> Self {
        Self {
            file,
            lines: vec![false; file.lines.len() + 2],
        }
    }

    fn add(&mut self, start: usize, end: usize) {
        let first = self.file.line_number(start);
        let last = self.file.line_number(end);
        match self.lines.get_mut(first..=last) {
            Some(lines) => lines.fill(true),
            None => self.file.root.arena().report_broken_tree(),
        }
    }

    fn add_node(&mut self, node: Syntax<'a>) {
        self.add(
            node.start_position(),
            node.end_position_before_trailing_trivia(),
        );
    }

    fn add_comments(&mut self) {
        let file = self.file;
        for comment in &file.comments {
            self.add(comment.start, comment.end());
        }
        let is_code = |token: &TokenSyntax<'_>| token.token_kind() != TokenKind::EndOfFile;
        for (ignored, has_code) in self.lines.iter_mut().zip(lines_with_code(file, is_code)) {
            *ignored &= !has_code;
        }
    }

    fn add_function_declarations(&mut self) {
        let file = self.file;
        for function in file.nodes::<FunctionDeclSyntax<'_>>() {
            self.add_declaration(*function, function.body().map(|body| *body));
        }
        for initializer in file.nodes::<InitializerDeclSyntax<'_>>() {
            self.add_declaration(*initializer, initializer.body().map(|body| *body));
        }
        for subscript in file.nodes::<SubscriptDeclSyntax<'_>>() {
            self.add_declaration(*subscript, subscript.accessor_block().map(|block| *block));
        }
        for declaration in file.nodes::<MacroDeclSyntax<'_>>() {
            self.add_declaration(*declaration, None);
        }
    }

    fn add_declaration(&mut self, declaration: Syntax<'a>, body: Option<Syntax<'a>>) {
        let last = body
            .and_then(|body| body.first_token())
            .and_then(|brace| brace.previous_token())
            .map_or_else(
                || declaration.end_position_before_trailing_trivia(),
                |token| token.end_position_before_trailing_trivia(),
            );
        self.add(declaration.start_position(), last);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::{findings, linted};

    #[test]
    fn urls_and_literals_are_not_counted() {
        for (source, length) in [
            ("// see http://a.bc/d_(e)?f=1, g", 10),
            ("// \"ab://\\(cccccccccccccccccccccccc)\"", 5),
            ("let a = #colorLiteral(red: 1, blue: 2)", 9),
            ("// #imageLiteral(#colorLiteral(a))", 4),
        ] {
            let found = linted("line_length", "warning: 1\nignores_urls: true", source);
            let expected = format!("currently it has {length} characters");
            assert!(found[0].reason.ends_with(&expected), "{found:?}");
        }
    }

    #[test]
    fn a_body_is_not_part_of_a_function_declaration() {
        let options = "warning: 9\nignores_function_declarations: true";
        let source = "@available(*)\nfunc aaaaaaaa()\n{ bbbbbbbbbbb() }\nprotocol C {\n  subscript(a: D) -> E { get }\n}";
        assert_eq!(findings("line_length", options, source), ["3:1", "4:1"]);
    }

    #[test]
    fn comments_next_to_code_are_counted() {
        let options = "warning: 9\nignores_comments: true";
        let source =
            "/* aaaaaaaaa\nbbbbbbbbbbbb */ // c\nlet a = 1 // d\n/* eeeeeeeeee\n */ let f = 1";
        assert_eq!(findings("line_length", options, source), ["3:1", "5:1"]);
    }

    #[test]
    fn a_shebang_is_not_counted() {
        let source = "#!/usr/bin/swift\nlet abcde = 1";
        assert_eq!(findings("line_length", "warning: 9", source), ["2:1"]);
    }

    #[test]
    fn invalid_patterns_are_skipped() {
        let options = "warning: 5\nexcluded_lines_patterns: ['(', '^let']";
        let source = "let a = 1\n// let b";
        assert_eq!(findings("line_length", options, source), ["2:1"]);
    }

    #[test]
    fn a_comment_at_the_end_of_the_file_is_a_comment() {
        let options = "{warning: 5, ignores_comments: true}";
        assert!(findings("line_length", options, "a()\n// a comment").is_empty());
        assert_eq!(findings("line_length", options, "a()\nabcdef()"), ["2:1"]);
    }
}
