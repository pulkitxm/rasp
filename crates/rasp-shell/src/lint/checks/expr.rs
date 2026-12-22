use super::super::words::literal;
use super::commands::{Arg, Cmd, globs, has_glob, stmt_span};
use super::{Lint, Severity};
use crate::ast::{Word, WordPart};

const KEPT: &[&str] = &[
    ":", "<", ">", "<=", ">=", "match", "length", "substr", "index",
];
const NAMED: &[&str] = &["match", "length", "substr", "index"];

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    if cmd.base().as_deref() != Some("expr") {
        return;
    }
    let args = cmd.rest();
    if !args
        .iter()
        .any(|(_, word)| literal(word).is_some_and(|text| KEPT.contains(&text.as_str())))
    {
        let span = cmd.word(lint.tree);
        lint.span(
            2003,
            Severity::Style,
            span,
            "Use `$((...))`, `${...}` or `[[ ]]` in place of `expr`.",
        );
    }
    operands(lint, cmd, args);
}

fn operands(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>, args: &[Arg<'_>]) {
    let missing = "`expr` needs each operator and operand as a separate argument.";
    match args {
        [(id, word)] if !many(word) => lint.at(2307, Severity::Warning, *id, missing),
        [(_, first), (_, second)]
            if !many(first) && !many(second) && literal(first).as_deref() != Some("length") =>
        {
            let span = stmt_span(lint.tree, cmd.id);
            lint.span(2307, Severity::Warning, span, missing);
        }
        [_, (_, colon), (id, pattern)]
            if literal(colon).as_deref() == Some(":") && has_glob(pattern) =>
        {
            lint.at(
                2305,
                Severity::Warning,
                *id,
                "Quote this regular expression, or the shell expands it as a file pattern.",
            );
        }
        _ => {}
    }
    if let [(id, first), _, ..] = args
        && literal(first).is_some_and(|text| NAMED.contains(&text.as_str()))
    {
        lint.at(
            2308,
            Severity::Info,
            *id,
            "This `expr` keyword is not portable. Use a shell expansion or `:`.",
        );
    }
}

pub(super) fn many(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Lit(lit) => globs(&lit.value) || super::super::flow::has_braces(&lit.value),
        WordPart::Glob(_) | WordPart::Param(_) | WordPart::Cmd(_) => true,
        WordPart::Double(double) => double.parts.iter().any(is_list),
        _ => false,
    })
}

pub(super) fn is_list(part: &WordPart) -> bool {
    let WordPart::Param(param) = part else {
        return false;
    };
    super::super::words::param_name(param) == Some("@")
        || matches!(&param.index, Some(crate::ast::ArithmExpr::Word(word)) if super::super::flow::plain(word) == Some("@"))
}
