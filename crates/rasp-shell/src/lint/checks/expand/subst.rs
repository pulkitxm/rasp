use super::super::super::context::{Context, context, split_element};
use super::super::super::tree::Id;
use super::super::super::words::{literal, plain_command};
use super::array::brace_parts;
use super::command::visible_text;
use super::flat::may_match_files;
use super::{Lint, Severity, continues, mark};
use crate::ast::{CmdSubst, Command, Stmt, SubstForm, Word, WordPart};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Command(Command::Call(call)) = tree.node(id) {
            repeated(lint, id, &call.args);
        }
        let Node::Part(WordPart::Cmd(subst)) = tree.node(id) else {
            continue;
        };
        if useless_echo(subst) {
            mark(
                lint,
                2116,
                Severity::Style,
                id,
                "This `echo` only repeats its arguments. Use them directly.",
            );
        }
        if subst.stmts.is_empty() || numbers(subst) {
            continue;
        }
        let split = match context(tree, lint.shell, id) {
            Context::Argument | Context::Redirect => true,
            Context::Element => split_element(tree, lint.shell, id),
            _ => false,
        };
        if split {
            mark(
                lint,
                2046,
                Severity::Warning,
                id,
                "Quote this substitution, or its output is split into words.",
            );
        }
    }
}

fn numbers(subst: &CmdSubst) -> bool {
    let [stmt] = subst.stmts.as_slice() else {
        return false;
    };
    let Some(Command::Call(call)) = &stmt.cmd else {
        return false;
    };
    let name = call.args.get(usize::from(
        call.args
            .first()
            .and_then(literal)
            .is_some_and(|name| plain_command(&name)),
    ));
    !stmt.negated
        && !stmt.background
        && name
            .and_then(literal)
            .is_some_and(|name| matches!(name.as_ref(), "seq" | "pgrep"))
}

fn single(subst: &CmdSubst) -> Option<&Stmt> {
    let [stmt] = subst.stmts.as_slice() else {
        return None;
    };
    (stmt.cmd.is_some() && matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes))
        .then_some(stmt)
}

fn lone(word: &Word) -> bool {
    let part = match word.parts.as_slice() {
        [WordPart::Double(double)] if !double.dollar => match double.parts.as_slice() {
            [part] => part,
            _ => return false,
        },
        [part] => part,
        _ => return false,
    };
    matches!(part, WordPart::Cmd(subst) if single(subst).is_some())
}

fn repeated(lint: &mut Lint<'_, '_>, id: Id, args: &[Word]) {
    let (words, nth) = match args {
        [first, rest @ ..] if literal(first).is_some_and(|name| name == "builtin") => (rest, 2),
        _ => (args, 1),
    };
    if let [name, word] = words
        && lone(word)
        && literal(name).is_some_and(|name| name == "echo")
        && let Some((word, _)) = lint.tree.words(id).nth(nth)
        && !continues(lint.tree, word)
    {
        mark(
            lint,
            2005,
            Severity::Style,
            word,
            "This `echo` only repeats the output of the command. Run the command directly.",
        );
    }
}

fn useless_echo(subst: &CmdSubst) -> bool {
    let Some(stmt) = single(subst) else {
        return false;
    };
    let Some(Command::Call(call)) = &stmt.cmd else {
        return false;
    };
    let prefixed = call
        .args
        .first()
        .and_then(literal)
        .is_some_and(|name| plain_command(&name) || name == "busybox");
    let words = call.args.get(usize::from(prefixed)..).unwrap_or_default();
    let [name, args @ ..] = words else {
        return false;
    };
    let copies = match args {
        [] => false,
        [word] => !lone(word),
        _ => true,
    };
    copies
        && !stmt.negated
        && !stmt.background
        && literal(name).is_some_and(|name| name == "echo")
        && !args
            .first()
            .is_some_and(|word| visible_text(word).starts_with('-'))
        && !args
            .iter()
            .any(|word| may_match_files(word) || !brace_parts(word).is_empty())
}
