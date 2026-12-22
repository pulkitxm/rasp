use super::super::super::tree::Id;
use super::array::{brace_parts, in_braces};
use super::flat::{expands_to_files, has_glob};
use super::{Lint, Severity};
use crate::ast::{Command, Loop, ParamExp, TestExpr, WordPart};
use crate::lint::fix::Edit;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::CaseItem(_) => {
                for (pattern, word) in tree.words(id) {
                    if word.parts.iter().any(is_expansion) && !has_glob(word) {
                        lint.at(
                            2254,
                            Severity::Warning,
                            pattern,
                            "Quote this expansion to match its value as text and not as a pattern.",
                        );
                    }
                }
            }
            Node::Test(TestExpr::Binary(test))
                if matches!(test.op, Token::Equal | Token::Nequal | Token::Assgn) =>
            {
                if let TestExpr::Word(word) = &test.y
                    && matches!(word.parts.as_slice(), [WordPart::Param(_)])
                    && let Some(right) = tree.children(id).nth(1)
                {
                    lint.at(
                        2053,
                        Severity::Warning,
                        right,
                        "Quote the right side to compare it as text and not as a pattern.",
                    );
                }
            }
            Node::Assign(assign) => {
                if assign.name.is_some()
                    && let Some((value, word)) = tree.words(id).last()
                    && assign.value.is_some()
                    && expands_to_files(word)
                {
                    lint.at(
                        2125,
                        Severity::Warning,
                        value,
                        "An assignment does not expand file patterns or braces. Quote the value, or use an array.",
                    );
                }
            }
            Node::Part(WordPart::Param(param)) if trims(param) => trimmed(lint, id),
            Node::Command(Command::For(cmd)) if !cmd.select => {
                if let Loop::Words(_) = &cmd.header {
                    looped(lint, id);
                }
            }
            _ => {}
        }
    }
}

const fn is_expansion(part: &WordPart) -> bool {
    matches!(part, WordPart::Param(_) | WordPart::Cmd(_))
}

fn trims(param: &ParamExp) -> bool {
    param.index.is_none()
        && param.exp.as_ref().is_some_and(|exp| {
            matches!(
                exp.op,
                Token::Hash | Token::DblHash | Token::Perc | Token::DblPerc
            )
        })
}

fn trimmed(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    for (word, _) in tree.words(id) {
        for part in tree.children(word) {
            if matches!(tree.node(part), Node::Part(part) if is_expansion(part)) {
                let fix = Edit::quote(tree.span(part), lint.depth(part));
                lint.fixable(
                    2295,
                    Severity::Info,
                    lint.tree.span(part),
                    "Quote this inner expansion to remove its value as text and not as a pattern.",
                    fix,
                );
            }
        }
    }
}

fn looped(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let items = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::List("in")));
    for (word_id, word) in items.into_iter().flat_map(|items| tree.words(items)) {
        if !has_glob(word) {
            continue;
        }
        let braces = brace_parts(word);
        for (at, part) in tree.children(word_id).enumerate() {
            let expands = matches!(tree.node(part), Node::Part(part) if is_expansion(part));
            if expands && !in_braces(&braces, at) {
                lint.at(
                    2231,
                    Severity::Info,
                    part,
                    "Quote this expansion, or spaces in its value split the pattern.",
                );
            }
        }
    }
}
