mod files;
mod lines;
mod multiline;
mod tokens;
mod whole;

use super::super::Build;
use super::super::options::Options;
use super::super::pattern::Pattern;

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AvoidEscapedUnicodeCharacters", tokens::unicode_escapes),
    ("FileTabCharacter", lines::tab_character),
    ("IllegalToken", tokens::illegal_token),
    ("IllegalTokenText", tokens::illegal_text),
    ("LineEnding", files::line_ending),
    ("NewlineAtEndOfFile", files::last_newline),
    ("OrderedProperties", files::other_files),
    ("Regexp", whole::build),
    ("RegexpMultiline", multiline::build),
    ("RegexpOnFilename", files::name),
    ("RegexpSingleline", lines::single_line),
    ("RegexpSinglelineJava", lines::single_line_java),
    ("TodoComment", tokens::todo),
    ("Translation", files::translation),
    ("UniqueProperties", files::other_files),
];

struct Search {
    pattern: Pattern,
    minimum: usize,
    maximum: usize,
    message: String,
}

impl Search {
    fn new(options: &mut Options<'_>, flags: &str) -> Self {
        let ignores_case = options.flag("ignoreCase", false);
        let flags = if ignores_case {
            format!("i{flags}")
        } else {
            flags.to_owned()
        };
        Self {
            pattern: options.pattern_with("format", "$.", &flags),
            minimum: options.number("minimum", 0),
            maximum: options.number("maximum", 0),
            message: message(options, "The text matches the pattern"),
        }
    }
}

fn message(options: &mut Options<'_>, default: &'static str) -> String {
    let given = options.given("message").filter(|text| !text.is_empty());
    given.unwrap_or(default).to_owned()
}
