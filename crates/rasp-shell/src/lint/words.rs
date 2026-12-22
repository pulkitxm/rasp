use crate::ast::{Assign, Command, ParamExp, Word, WordPart};

pub(super) fn unescape(text: &str, quoted: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\n') => {}
            Some(next) if quoted && !matches!(next, '$' | '`' | '"' | '\\') => {
                out.push('\\');
                out.push(next);
            }
            Some(next) => out.push(next),
            None => out.push('\\'),
        }
    }
    out
}

pub(super) fn part_literal(part: &WordPart, quoted: bool) -> Option<String> {
    match part {
        WordPart::Lit(lit) => Some(unescape(&lit.value, quoted)),
        WordPart::Single(single) => Some(single.value.clone()),
        WordPart::Double(double) => double
            .parts
            .iter()
            .map(|part| part_literal(part, true))
            .collect(),
        _ => None,
    }
}

pub(super) fn literal(word: &Word) -> Option<String> {
    word.parts
        .iter()
        .map(|part| part_literal(part, false))
        .collect()
}

pub(super) fn param_name(param: &ParamExp) -> Option<&str> {
    param.param.as_ref().map(|lit| lit.value.as_str())
}

pub(super) fn is_name(text: &str) -> bool {
    crate::lexer::valid_name(text)
}

pub(super) fn assign_name(assign: &Assign) -> Option<&str> {
    assign.name.as_ref().map(|lit| lit.value.as_str())
}

pub(super) fn command_name(cmd: &Command) -> Option<String> {
    match cmd {
        Command::Call(call) => call.args.first().and_then(literal),
        Command::Decl(decl) => Some(decl.variant.value.clone()),
        Command::Let(_) => Some("let".to_owned()),
        _ => None,
    }
}

pub(super) fn plain_command(name: &str) -> bool {
    matches!(name, "exec" | "command" | "builtin" | "run")
}
