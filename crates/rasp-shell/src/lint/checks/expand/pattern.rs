use super::super::super::tree::Id;
use super::array::{brace_parts, in_braces};
use super::{Lint, Severity};
use crate::ast::{Command, Loop, ParamExp, TestExpr, Word, WordPart};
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

pub(super) fn has_glob(word: &Word) -> bool {
    let mut open = false;
    word.parts.iter().any(|part| {
        let WordPart::Lit(lit) = part else {
            return matches!(part, WordPart::Glob(_));
        };
        let mut chars = lit.value.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => drop(chars.next()),
                '*' | '?' => return true,
                '[' => open = true,
                ']' if open => return true,
                _ => {}
            }
        }
        false
    })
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
                lint.at(
                    2295,
                    Severity::Info,
                    part,
                    "Quote this inner expansion to remove its value as text and not as a pattern.",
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
