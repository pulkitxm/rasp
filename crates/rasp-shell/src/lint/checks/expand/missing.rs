use super::super::super::shell::Shell;
use super::super::super::tree::Id;
use super::super::super::words::literal;
use super::command::leading_text;
use super::flat::expands_to_files;
use super::looped::several;
use super::name::command_span;
use super::tool::base;
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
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
            "mv" if alone(args) => lint.span(
                2224,
                Severity::Error,
                command_span(tree, id),
                "This `mv` has no destination.",
            ),
            "ln" if alone(args) => lint.span(
                2226,
                Severity::Warning,
                command_span(tree, id),
                "This `ln` has no destination, so the link is made in the current directory.",
            ),
            "." if name == "." && matches!(lint.shell, Shell::Sh | Shell::Dash) => {
                if let Some((word, _)) = tree.words(id).nth(2) {
                    lint.at(
                        2240,
                        Severity::Warning,
                        word,
                        "`.` does not pass arguments to the script in this shell. Set variables instead.",
                    );
                }
            }
            _ => {}
        }
    }
}

fn first_word(lint: &mut Lint<'_, '_>, id: Id, code: u16, message: &str) {
    if let Some((word, _)) = lint.tree.words(id).next() {
        lint.at(code, Severity::Info, word, message);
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

fn alone(args: &[Word]) -> bool {
    let mut files = 0;
    for word in args {
        let text = leading_text(word);
        if let Some(name) = text.strip_prefix("--") {
            let name = name.split('=').next().unwrap_or_default();
            if "target-directory".starts_with(name) {
                return false;
            }
        } else if let Some(letters) = text.strip_prefix('-') {
            if letters.contains('t') {
                return false;
            }
        } else {
            let unknown = expands_to_files(word)
                || word
                    .parts
                    .iter()
                    .any(|part| !matches!(part, WordPart::Cmd(_)) && several(part));
            if unknown {
                return false;
            }
            files += 1;
        }
    }
    files == 1
}
