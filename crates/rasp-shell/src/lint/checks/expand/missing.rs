use super::super::super::tree::{Id, Tree};
use super::super::super::words::literal;
use super::flat::{expands_to_files, searched_text};
use super::looped::several;
use super::name::command_span;
use super::tool::base;
use super::{Lint, Severity, mark};
use crate::ast::{Command, Word, WordPart};
use crate::lint::words::leading_text;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        let Node::Command(Command::Call(call)) = tree.node(id) else {
            continue;
        };
        let Some((name, args)) = call.args.split_first() else {
            continue;
        };
        let Some(name) = literal(name) else {
            continue;
        };
        match base(&name) {
            "find" if starts_nowhere(args) => first_word(
                lint,
                id,
                2185,
                "Name the directory to search, because not every `find` has a default.",
            ),
            "fgrep" => first_word(lint, id, 2197, "Use `grep -F`, which every system has."),
            "mv" if alone(tree, id, args) => lint.span(
                2224,
                Severity::Error,
                command_span(tree, id),
                "This `mv` has no destination.",
            ),
            "cp" if alone(tree, id, args) => lint.span(
                2225,
                Severity::Error,
                command_span(tree, id),
                "This `cp` has no destination.",
            ),
            "ln" if alone(tree, id, args) => lint.span(
                2226,
                Severity::Warning,
                command_span(tree, id),
                "This `ln` has no destination, so the link is made in the current directory.",
            ),
            _ => {}
        }
    }
}

fn first_word(lint: &mut Lint<'_, '_>, id: Id, code: u16, message: &str) {
    if let Some((word, _)) = lint.tree.words(id).next() {
        mark(lint, code, Severity::Info, word, message);
    }
}

fn starts_nowhere(args: &[Word]) -> bool {
    let texts: Vec<String> = args.iter().map(leading_text).collect();
    if texts.iter().any(|text| text == "--help") {
        return false;
    }
    let option = |text: &String| {
        text.strip_prefix('-').is_some_and(|letters| {
            letters.chars().count() == 1
                || letters.chars().all(|c| "HLPEXdfsxO0123456789".contains(c))
        })
    };
    let first = texts
        .iter()
        .zip(args)
        .find(|(text, word)| literal(word).is_none() || !option(text));
    first.is_none_or(|(text, _)| text.starts_with('-') && text != "-files0-from")
}

fn alone(tree: &Tree<'_>, id: Id, args: &[Word]) -> bool {
    let mut files = split_targets(tree, id);
    let mut ended = false;
    for word in args {
        let text = searched_text(word);
        let named = text.strip_prefix("--").filter(|_| !ended);
        let unnamed = named.is_some_and(|name| name.is_empty() || name.starts_with('='));
        if unnamed && expands_to_files(word) {
            return false;
        } else if unnamed {
            files += 1;
            ended = text == "--";
        } else if let Some(name) = named {
            let name = name.split('=').next().unwrap_or_default();
            if "target-directory".starts_with(name) {
                return false;
            }
        } else if let Some(letters) = text.strip_prefix('-').filter(|_| !ended) {
            if letters.contains('t') {
                return false;
            }
        } else {
            let unknown = expands_to_files(word)
                || word
                    .parts
                    .iter()
                    .any(|part| !matches!(part, WordPart::Cmd(_)) && several(tree, part));
            if unknown {
                return false;
            }
            files += 1;
        }
    }
    files == 1
}

fn split_targets(tree: &Tree<'_>, id: Id) -> usize {
    tree.parent(id)
        .into_iter()
        .flat_map(|stmt| tree.children(stmt))
        .filter(|id| match tree.node(*id) {
            Node::Redirect(redir) if matches!(redir.op, Token::DplOut | Token::DplIn) => {
                let word = &redir.word;
                let first = match word.parts.first() {
                    Some(WordPart::Lit(lit)) => lit.value.as_str(),
                    _ => "",
                };
                let rest = first
                    .strip_prefix('-')
                    .unwrap_or_else(|| first.trim_start_matches(|c: char| c.is_ascii_digit()));
                let closes = rest == "-" && !first.starts_with('-');
                rest.len() < first.len()
                    && !closes
                    && !rest.starts_with('#')
                    && (!rest.is_empty() || word.parts.len() > 1)
            }
            _ => false,
        })
        .count()
}
