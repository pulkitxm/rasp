use super::commands::{Arg, Cmd, has_glob, text, word_span};
use super::{Lint, Severity};
use crate::ast::{Word, WordPart};

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    if !cmd.runs(&["printf"]) {
        return;
    }
    let Some(&(id, format)) = format_args(cmd.args()).first() else {
        return;
    };
    if dynamic(format) && !has_percent(format) {
        let span = word_span(lint.tree, id);
        lint.span(
            2059,
            Severity::Info,
            span,
            "Keep expansions out of the format. Use `printf '%s' \"$value\"`.",
        );
    }
}

pub(super) fn format_args<'s, 'a>(args: &'s [Arg<'a>]) -> &'s [Arg<'a>] {
    let first = text(args.first()).unwrap_or_default();
    let skipped = match first {
        "--" => 1,
        "-v" => 2,
        _ if first.starts_with("-v") => 1,
        _ => 0,
    };
    let rest = args.get(skipped..).unwrap_or_default();
    if skipped > 0 && first != "--" && text(rest.first()) == Some("--") {
        return rest.get(1..).unwrap_or_default();
    }
    rest
}

fn dynamic(word: &Word) -> bool {
    has_glob(word)
        || word.parts.iter().any(|part| match part {
            WordPart::Lit(lit) => super::super::flow::has_braces(&lit.value),
            WordPart::Single(_) => false,
            WordPart::Double(double) => double
                .parts
                .iter()
                .any(|part| !matches!(part, WordPart::Lit(_))),
            _ => true,
        })
}

fn has_percent(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Lit(lit) => lit.value.contains('%'),
        WordPart::Single(single) => single.value.contains('%'),
        WordPart::Double(double) => double
            .parts
            .iter()
            .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('%'))),
        _ => false,
    })
}
