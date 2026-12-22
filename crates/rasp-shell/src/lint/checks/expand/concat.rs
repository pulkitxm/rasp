use super::super::super::context::{Context, context};
use super::super::super::tree::{Id, Tree};
use super::super::super::words::literal;
use super::array::{brace_parts, every_element, in_braces};
use super::bracket::{Operand, operands};
use super::{Lint, Severity};
use crate::ast::{Command, SubstForm, TestExpr, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Word(word) => {
                between(lint, id, word);
                joined(lint, id, word);
                if holds_array(word) {
                    assigned(lint, id);
                }
            }
            Node::Command(Command::Call(call))
                if call
                    .args
                    .first()
                    .and_then(literal)
                    .is_some_and(|name| name == "[") =>
            {
                bracket(lint, id, &call.args);
            }
            _ => {}
        }
    }
}

const fn double(part: &WordPart) -> Option<&[WordPart]> {
    match part {
        WordPart::Double(double) if !double.dollar => Some(double.parts.as_slice()),
        _ => None,
    }
}

const fn is_expansion(part: &WordPart) -> bool {
    matches!(
        part,
        WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_)
    )
}

struct Piece<'a> {
    span: (usize, usize),
    part: Option<(usize, Id, &'a WordPart)>,
}

impl<'a> Piece<'a> {
    fn quoted(&self) -> Option<&'a [WordPart]> {
        self.part.and_then(|(_, _, part)| double(part))
    }
}

fn pieces<'a>(tree: &Tree<'a>, id: Id, word: &'a Word) -> Vec<Piece<'a>> {
    let mut found: Vec<Piece<'a>> = Vec::new();
    for (at, (part_id, part)) in tree.children(id).zip(&word.parts).enumerate() {
        let mut span = tree.span(part_id);
        if let Some(before) = found.last_mut()
            && before.span.1 < span.0
        {
            let last = before.span.1;
            if matches!(part, WordPart::Lit(_)) {
                span.0 = last;
            } else if matches!(before.part, Some((_, _, WordPart::Lit(_)))) {
                before.span.1 = span.0;
            } else {
                found.push(Piece {
                    span: (last, span.0),
                    part: None,
                });
            }
        }
        found.push(Piece {
            span,
            part: Some((at, part_id, part)),
        });
    }
    found
}

fn between(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let tree = lint.tree;
    if word.parts.iter().filter_map(double).nth(1).is_none() {
        return;
    }
    for three in pieces(tree, id, word).windows(3) {
        let [before, middle, after] = three else {
            continue;
        };
        let (Some(before), Some(after)) = (before.quoted(), after.quoted()) else {
            continue;
        };
        let text = match middle.part {
            Some((_, id, WordPart::Param(_))) => {
                unquoted(lint, id);
                continue;
            }
            Some((_, id, WordPart::Cmd(subst))) if subst.form != SubstForm::Backquotes => {
                unquoted(lint, id);
                continue;
            }
            Some((at, _, WordPart::Lit(lit))) if !separates(word, at, &lit.value) => {
                lit.value.as_str()
            }
            None => "",
            _ => continue,
        };
        let expansions =
            matches!((before, after), ([a], [b]) if is_expansion(a) && is_expansion(b));
        if !expansions && plain_text(text) && holds_words(tree, id) {
            lint.span(
                2140,
                Severity::Warning,
                middle.span,
                "This text is outside the quotes around it. Escape the inner quotes if they are meant as text.",
            );
        }
    }
}

fn separates(word: &Word, at: usize, text: &str) -> bool {
    brace_parts(word).into_iter().any(|(from, to)| {
        (from..=to).contains(&at) && (at == from || at == to || text.contains(','))
    })
}

fn unquoted(lint: &mut Lint<'_, '_>, id: Id) {
    lint.at(
        2027,
        Severity::Warning,
        id,
        "The quotes around this expansion end before it, so it is not quoted.",
    );
}

fn plain_text(text: &str) -> bool {
    !matches!(text, "=" | ":" | "/")
        && !text.contains(['*', '?', '['])
        && !text
            .split('{')
            .skip(1)
            .any(|rest| rest.find('}').is_some_and(|end| end > 0))
}

fn holds_words(tree: &Tree<'_>, id: Id) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    match tree.node(parent) {
        Node::Part(_) | Node::Arithm(_) => false,
        Node::List(name) => name == "in",
        Node::Test(_) => !tree.parent(parent).is_some_and(|above| {
            matches!(tree.node(above), Node::Test(TestExpr::Binary(test)) if test.op == Token::TsReMatch)
                && tree.children(above).nth(1) == Some(parent)
        }),
        _ => true,
    }
}

fn array_part(part: &WordPart) -> bool {
    matches!(part, WordPart::Param(param) if every_element(param))
}

pub(super) fn holds_array(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Double(double) => double.parts.iter().any(array_part),
        part => array_part(part),
    })
}

fn joined(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let size: usize = word
        .parts
        .iter()
        .map(|part| double(part).map_or(1, <[WordPart]>::len))
        .sum();
    if size < 2 || !holds_array(word) {
        return;
    }
    let tree = lint.tree;
    let braces = brace_parts(word);
    let Some(first) = tree
        .children(id)
        .zip(&word.parts)
        .enumerate()
        .filter(|(at, _)| !in_braces(&braces, *at))
        .flat_map(|(_, (part_id, part))| {
            let inner = double(part).map(|parts| tree.children(part_id).zip(parts));
            std::iter::once((part_id, part)).chain(inner.into_iter().flatten())
        })
        .find(|(_, part)| array_part(part))
        .map(|(id, _)| id)
    else {
        return;
    };
    if matches!(
        context(tree, lint.shell, id),
        Context::Argument | Context::CommandName | Context::Redirect
    ) {
        lint.at(
            2145,
            Severity::Error,
            first,
            "The text beside this expansion joins only the first or last element. Use `*` or a separate argument.",
        );
    }
}

fn assigned(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Some(parent) = tree.parent(id) else {
        return;
    };
    match tree.node(parent) {
        Node::Assign(assign) if assign.name.is_some() => lint.at(
            2124,
            Severity::Warning,
            id,
            "This joins all elements into one string. Assign an array, or use `*` instead of `@`.",
        ),
        Node::Test(_) => lint.at(
            2199,
            Severity::Error,
            id,
            "All elements are joined into one string here. Use a loop, or `*` instead of `@`.",
        ),
        _ => {}
    }
}

fn bracket(lint: &mut Lint<'_, '_>, id: Id, args: &[Word]) {
    if !args.iter().any(holds_array) {
        return;
    }
    let ids: Vec<Id> = lint.tree.words(id).map(|(id, _)| id).collect();
    for operand in operands(args) {
        let (first, second) = match operand {
            Operand::Unary(_, at) => (at, None),
            Operand::Single(_) => continue,
            Operand::Binary(left, right) => (left, Some(right)),
        };
        for at in std::iter::once(first).chain(second) {
            if args.get(at).is_some_and(holds_array)
                && let Some(word) = ids.get(at)
            {
                lint.at(
                    2198,
                    Severity::Warning,
                    *word,
                    "`[` compares one value, not all elements. Use a loop, or `*` instead of `@`.",
                );
            }
        }
    }
}
