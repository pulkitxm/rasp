use super::super::flow::func_names;
use super::super::tree::{Id, Tree};
use super::super::words::{literal, param_name};
use super::commands::{Cmd, has_glob, leading, operands, stmt_span, text, word_span};
use super::cond::{Cond, is_test, of};
use super::output::format_args;
use super::pipes::{call_of, is_pipe, pipeline};
use super::status::function_body;
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::lint::fix::Edit;
use crate::token::Token;
use crate::walk::Node;

const SHELL_ONLY: &[&str] = &[
    "cd", "command", "declare", "eval", "exec", "exit", "export", "hash", "history", "local",
    "popd", "pushd", "read", "readonly", "return", "set", "source", "trap", "type", "typeset",
    "ulimit", "umask", "unset", "wait",
];

pub(super) struct Enabled(Vec<String>);

impl Enabled {
    pub(super) fn has(&self, name: &str) -> bool {
        self.0.iter().any(|found| found == name || found == "all")
    }
}

pub(super) fn file(lint: &Lint<'_, '_>) -> Enabled {
    Enabled(lint.directives.enabled.clone())
}

pub(super) fn call(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>, enabled: &Enabled) {
    fixed_format(lint, cmd);
    spaced_sum(lint, cmd);
    match cmd.base().as_deref() {
        Some("sudo" | "doas" | "run0") => raised(lint, cmd),
        Some("which") if enabled.has("deprecate-which") => {
            let span = cmd.word(lint.tree);
            lint.span(
                2230,
                Severity::Info,
                span,
                "`which` is not standard. Use `command -v`.",
            );
        }
        _ => {}
    }
    if cmd.first().as_deref() == Some("eval") {
        quoted_list(lint, cmd);
    }
}

fn fixed_format(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    if !cmd.runs(&["printf"]) {
        return;
    }
    let [(id, format), _, ..] = format_args(cmd.args()) else {
        return;
    };
    let braces = format.parts.iter().any(
        |part| matches!(part, WordPart::Lit(lit) if super::super::flow::has_braces(&lit.value)),
    );
    if literal(format).is_some_and(|text| !takes_value(&text)) && !has_glob(format) && !braces {
        let span = word_span(lint.tree, *id);
        lint.span(
            2182,
            Severity::Error,
            span,
            "The format has no place for the arguments. Add `%s`.",
        );
    }
}

fn takes_value(format: &str) -> bool {
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            continue;
        }
        match chars.next() {
            None | Some('%') => {}
            Some('(') if !chars.as_str().contains(')') => {}
            Some(_) => return true,
        }
    }
    false
}

fn spaced_sum(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let assigns = match lint.tree.node(cmd.id) {
        Node::Command(Command::Call(call)) => call.assigns.len(),
        _ => 0,
    };
    let Some((id, word)) = cmd.words.first().filter(|_| assigns == 1) else {
        return;
    };
    if matches!(literal(word).as_deref(), Some("+" | "-" | "*" | "/")) {
        lint.at(
            2099,
            Severity::Warning,
            *id,
            "Use `$((...))` to calculate, as in `i=$((i + 1))`.",
        );
    }
}

fn raised(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let Some((_, at)) = operands(cmd.rest(), "AbEHknPSva:c:g:h:p:r:T:u:") else {
        return;
    };
    let name = cmd.rest().get(at).and_then(|(_, word)| literal(word));
    if name.is_some_and(|name| SHELL_ONLY.contains(&name.as_str())) {
        let span = stmt_span(lint.tree, cmd.id);
        lint.span(
            2232,
            Severity::Warning,
            span,
            "This name belongs to the shell, so it is not a program to run. Use `sh -c`.",
        );
    }
}

fn quoted_list(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let tree = lint.tree;
    for (id, _) in cmd.rest() {
        for part in tree.children(*id).flat_map(|id| {
            let inner = if matches!(tree.node(id), Node::Part(WordPart::Double(_))) {
                tree.children(id).collect()
            } else {
                Vec::new()
            };
            std::iter::once(id).chain(inner)
        }) {
            let Node::Part(WordPart::Param(param)) = tree.node(part) else {
                continue;
            };
            let escaped = param.exp.as_ref().is_some_and(|exp| {
                exp.op == Token::At
                    && exp
                        .word
                        .as_ref()
                        .is_some_and(|word| literal(word).as_deref() == Some("Q"))
            });
            let several = param_name(param) == Some("@")
                || matches!(&param.index, Some(crate::ast::ArithmExpr::Word(word))
                    if literal(word).as_deref() == Some("@"));
            if escaped && several {
                lint.at(
                    2293,
                    Severity::Style,
                    part,
                    "Use `[*]` so that `eval` gets one text.",
                );
            }
        }
    }
}

pub(super) fn negated(lint: &mut Lint<'_, '_>, id: Id, enabled: &Enabled) {
    let tree = lint.tree;
    let inverted = matches!(tree.node(id), Node::Stmt(stmt) if stmt.negated)
        && enabled.has("avoid-negated-conditions")
        && tree
            .children(id)
            .find_map(|id| of(tree, id))
            .is_some_and(|cond| matches!(cond, Cond::Unary("-n" | "-z", ..)));
    if inverted {
        let start = tree.span(id).0;
        lint.span(
            2237,
            Severity::Style,
            (start, start + 1),
            "Use the opposite test: `-n` in place of `! -z`.",
        );
    }
}

fn last_leaf(tree: &Tree<'_>, stmt: Id) -> Option<Id> {
    let mut stmt = stmt;
    loop {
        if matches!(tree.node(stmt), Node::Stmt(stmt) if stmt.negated) {
            return None;
        }
        let id = tree
            .children(stmt)
            .find(|id| matches!(tree.node(*id), Node::Command(_)))?;
        if !matches!(tree.node(id), Node::Command(Command::Binary(_))) {
            return Some(stmt);
        }
        stmt = tree.after(id + 1);
    }
}

pub(super) fn background(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Stmt(stmt) = tree.node(id) else {
        return;
    };
    if stmt.background && last_leaf(tree, id).is_some_and(|id| is_test(tree, id)) {
        let start = stmt.semicolon.offset() as usize;
        let rest = tree.src.get(start + 1..).unwrap_or_default();
        let after = rest.trim_start_matches([' ', '\t']);
        let ended = after.starts_with(';') && !after.starts_with(";;");
        let stop = tree.src.len() - if ended { after.len() - 1 } else { rest.len() };
        let fix = vec![Edit::tail(stop, 0, "&", lint.mark(id))];
        lint.fixable(
            2265,
            Severity::Error,
            (start, stop),
            "`&` runs the test in the background. Use `&&`.",
            fix,
        );
    }
}

pub(super) fn piped(lint: &mut Lint<'_, '_>, id: Id, enabled: &Enabled) {
    let tree = lint.tree;
    let Node::Command(Command::Binary(binary)) = tree.node(id) else {
        return;
    };
    if binary.op == Token::Or {
        let left = tree
            .children(id + 1)
            .find(|id| matches!(tree.node(*id), Node::Command(cmd) if is_pipe(cmd)))
            .map_or(id + 1, |id| tree.after(id + 1));
        let right = tree.after(id + 1);
        let negated = matches!(tree.node(right), Node::Stmt(stmt) if stmt.negated);
        if is_test(tree, left) || (!negated && is_test(tree, right)) {
            let start = binary.op_pos.offset() as usize;
            let fix = vec![Edit::tail(start + 1, 0, "|", lint.depth(id) + 1)];
            lint.fixable(
                2266,
                Severity::Warning,
                (start, start + 1),
                "A test neither reads nor writes a pipe. Use `||`.",
                fix,
            );
        }
    }
    if enabled.has("useless-use-of-cat")
        && let Some(first) = pipeline(tree, id).and_then(|stages| stages.first().copied())
        && let Some(cmd) = call_of(tree, first)
        && cmd.base().as_deref() == Some("cat")
        && let [(id, word)] = cmd.rest()
        && one_file(word)
    {
        let span = word_span(tree, *id);
        lint.span(
            2002,
            Severity::Style,
            span,
            "`cat` is not needed. Use `command < file` or `command file`.",
        );
    }
}

fn one_file(word: &Word) -> bool {
    !leading(word).starts_with('-')
        && !has_glob(word)
        && !word.parts.iter().any(|part| match part {
            WordPart::Param(_) => true,
            WordPart::Lit(lit) => super::super::flow::has_braces(&lit.value),
            WordPart::Double(double) => double.parts.iter().any(super::expr::is_list),
            _ => false,
        })
}

pub(super) fn endless(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Node::Command(Command::Func(func)) = tree.node(id) else {
        return;
    };
    let Some(name) = func_names(func).next().filter(|name| *name != "[") else {
        return;
    };
    let Some(inside) = function_body(tree, id).and_then(|body| {
        matches!(
            tree.node(body),
            Node::Command(Command::Block(_) | Command::Subshell(_))
        )
        .then(|| tree.children(body).next())
        .flatten()
    }) else {
        return;
    };
    let mut first = tree
        .children(inside)
        .find(|id| matches!(tree.node(*id), Node::Stmt(_)));
    while let Some(stmt) = first {
        if matches!(tree.node(stmt), Node::Stmt(stmt) if stmt.negated) {
            return;
        }
        let command = tree
            .children(stmt)
            .find(|id| matches!(tree.node(*id), Node::Command(_)));
        let stages = match command.map(|id| (id, tree.node(id))) {
            Some((id, Node::Command(cmd))) if is_pipe(cmd) => {
                pipeline(tree, id).unwrap_or_default()
            }
            Some((id, Node::Command(Command::Binary(_)))) => {
                first = Some(id + 1);
                continue;
            }
            _ => vec![stmt],
        };
        for stage in stages {
            if let Some(cmd) = call_of(tree, stage)
                && text(cmd.words.first())
                    .is_some_and(|text| text.strip_prefix('\\').unwrap_or(text) == name)
                && let Some((id, _)) = cmd.words.first()
            {
                let (start, stop) = tree.span(*id);
                let escaped = tree
                    .src
                    .get(start..)
                    .is_some_and(|text| text.starts_with('\\'));
                let start = start + usize::from(escaped);
                let fix = vec![Edit::head(start, 0, "command ", lint.depth(*id))];
                lint.fixable(
                    2264,
                    Severity::Error,
                    (start, stop),
                    "This function calls itself without end. Use `command` to run the program.",
                    fix,
                );
            }
        }
        return;
    }
}

pub(super) fn translated(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut names = None;
    for id in 0..tree.len() {
        let Node::Part(WordPart::Double(double)) = tree.node(id) else {
            continue;
        };
        if let [WordPart::Lit(lit)] = double.parts.as_slice()
            && double.dollar
            && names
                .get_or_insert_with(|| super::shapes::assigned(tree))
                .contains(lit.value.as_str())
        {
            let fix = vec![Edit::head(tree.span(id).0, 2, "\"$", lint.depth(id))];
            lint.fixable(
                2256,
                Severity::Warning,
                lint.tree.span(id),
                "This is the name of a variable, not its value. Use `\"$name\"`.",
                fix,
            );
        }
    }
}
