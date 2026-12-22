use super::super::super::tree::{Id, Tree};
use super::super::super::words::{assign_name, literal};
use super::tool::{base, command_of, tool};
use super::{Lint, Severity};
use crate::ast::{Command, TestExpr, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const PROMPTS: &[&str] = &["PS1", "PS2", "PS3", "PS4", "PROMPT_COMMAND"];

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Word(word) = tree.node(id) {
            interrupted(lint, id, word);
        }
        if let Node::Part(WordPart::Single(single)) = tree.node(id)
            && !single.dollar
            && has_expansion(&single.value)
            && !expects_code(tree, id, &single.value)
        {
            lint.at(
                2016,
                Severity::Info,
                id,
                "Single quotes keep this expansion as text. Use double quotes if it should expand.",
            );
        }
    }
}

fn bare_length(text: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        let shown = match c {
            '[' | '{' | '}' | '*' | '?' | '@' | '+' | '!' | '$' => return Some(at),
            '\\' => chars.next().map_or(c, |(_, next)| next),
            _ => c,
        };
        if shown == '\n' && c == '\\' {
            return Some(at);
        }
        if !shown.is_alphanumeric() {
            return None;
        }
    }
    Some(text.len())
}

fn interrupted(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let tree = lint.tree;
    if word.parts.len() < 2 || !quotes_removed(tree, id) {
        return;
    }
    let mut last = None;
    for (id, part) in tree.children(id).zip(&word.parts) {
        let (start, stop) = tree.span(id);
        if let WordPart::Lit(_) = part
            && last == Some(start)
            && let Some(length) = bare_length(tree.text((start, stop)))
            && length > 0
        {
            lint.span(
                2026,
                Severity::Info,
                (start, start + length),
                "The quotes end before this word, so it is not quoted. Check the quotes around it.",
            );
        }
        last = matches!(part, WordPart::Single(single) if !single.dollar).then_some(stop);
    }
}

fn quotes_removed(tree: &Tree<'_>, id: Id) -> bool {
    match tree.parent(id).map(|id| tree.node(id)) {
        Some(Node::Redirect(redir)) => !redir.is_hdoc(),
        Some(Node::Arithm(_) | Node::List("orig")) => false,
        _ => true,
    }
}

fn has_expansion(text: &str) -> bool {
    let bytes = text.as_bytes();
    let dollar = bytes.windows(2).any(
        |pair| matches!(pair, [b'$', next] if matches!(next, b'{' | b'(' | b'_') || next.is_ascii_alphanumeric()),
    );
    dollar || {
        let mut parts = text.split('`').skip(1).peekable();
        std::iter::from_fn(|| parts.next().filter(|_| parts.peek().is_some()))
            .any(|inside| !inside.is_empty() && !inside.contains('\n'))
    }
}

fn expects_code(tree: &Tree<'_>, id: Id, text: &str) -> bool {
    let word = tree
        .ancestors(id)
        .find(|id| !matches!(tree.node(*id), Node::Part(WordPart::Double(_))));
    let holder = word.and_then(|word| tree.parent(word));
    if let Some(Node::Assign(assign)) = holder.map(|id| tree.node(id))
        && assign_name(assign).is_some_and(|name| PROMPTS.contains(&name))
    {
        return true;
    }
    if tested_name(tree, id) {
        return true;
    }
    let Some(command) = command_of(tree, id) else {
        return false;
    };
    let Node::Command(cmd) = tree.node(command) else {
        return false;
    };
    if tool(cmd).is_some_and(|name| takes_code(&name, text)) {
        return true;
    }
    let Command::Call(call) = cmd else {
        return false;
    };
    if let [git, filter, ..] = call.args.as_slice()
        && literal(git).is_some_and(|name| name == "git")
        && literal(filter).is_some_and(|name| name == "filter-branch")
    {
        return true;
    }
    let at = tree
        .words(command)
        .position(|(word, _)| (word..tree.after(word)).contains(&id));
    let before = at.and_then(|at| call.args.get(..at)).unwrap_or_default();
    shell_code(before) || tests_name(&call.args, before)
}

fn tested_name(tree: &Tree<'_>, id: Id) -> bool {
    tree.ancestors(id)
        .take_while(|id| !matches!(tree.node(*id), Node::Stmt(_)))
        .any(|id| matches!(tree.node(id), Node::Test(TestExpr::Unary(test)) if test.op == Token::TsVarSet))
}

fn tests_name(args: &[Word], before: &[Word]) -> bool {
    args.first()
        .and_then(literal)
        .is_some_and(|name| name == "[")
        && before.last().and_then(literal).is_some_and(|op| op == "-v")
}

fn takes_code(name: &str, text: &str) -> bool {
    matches!(
        name,
        "alias"
            | "bash"
            | "doas"
            | "docker"
            | "dpkg-query"
            | "eval"
            | "jq"
            | "ksh"
            | "let"
            | "oc"
            | "podman"
            | "rename"
            | "rg"
            | "sh"
            | "ssh"
            | "sudo"
            | "trap"
            | "unset"
            | "xprop"
            | "yq"
            | "zsh"
    ) || name.ends_with("awk")
        || name.starts_with("perl")
        || (name == "sed" && sed_script(text))
}

fn sed_script(text: &str) -> bool {
    text.split('$').skip(1).any(|rest| {
        let inner = rest.strip_prefix('{');
        if inner.is_some_and(|inner| {
            inner.is_empty() || inner.starts_with(|c: char| c == '/' || c.is_ascii_whitespace())
        }) {
            return true;
        }
        let mut chars = inner.unwrap_or(rest).chars();
        chars.next().is_some_and(|c| "acdgilpsxyGP".contains(c))
            && !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
    })
}

fn shell_code(before: &[Word]) -> bool {
    let mut words = before.iter().rev().map(literal).peekable();
    let Some(Some(flags)) = words.next() else {
        return false;
    };
    let Some(letters) = flags.strip_prefix('-') else {
        return false;
    };
    if !letters.contains('c') || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    while let Some(Some(word)) = words.next() {
        if matches!(words.peek(), Some(Some(flag)) if matches!(flag.as_str(), "-o" | "+o" | "-O" | "+O"))
        {
            drop(words.next());
        } else if !word.starts_with(['-', '+']) {
            return is_shell(base(&word));
        }
    }
    false
}

fn is_shell(name: &str) -> bool {
    matches!(
        name,
        "sh" | "bash" | "dash" | "ash" | "ksh" | "ksh88" | "ksh93" | "mksh" | "oksh" | "zsh"
    )
}
