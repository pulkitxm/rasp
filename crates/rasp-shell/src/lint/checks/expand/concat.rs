use super::super::super::context::{Context, context, split_element};
use super::super::super::tree::{Id, Tree};
use super::super::super::words::literal;
use super::super::tests::is_glob;
use super::array::{Braces, brace_parts, every_element};
use super::bracket::{Operand, operands};
use super::flat::{assigned_text, named_argument};
use super::{Lint, Severity, mark};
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
                if holds_array(tree, word) {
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
    let braces = brace_parts(word);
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
            Some((at, _, WordPart::Lit(lit))) if !separates(&braces, at, &lit.value) => {
                lit.value.as_str()
            }
            None => "",
            _ => continue,
        };
        let expansions =
            matches!((before, after), ([a], [b]) if is_expansion(a) && is_expansion(b));
        if !expansions && plain_text(text, tree.text(middle.span)) && holds_words(tree, id) {
            lint.span(
                2140,
                Severity::Warning,
                middle.span,
                "This text is outside the quotes around it. Escape the inner quotes if they are meant as text.",
            );
        }
    }
}

fn separates(braces: &Braces, at: usize, text: &str) -> bool {
    braces.hold(at) && (braces.end_at(at) || text.contains(','))
}

fn unquoted(lint: &mut Lint<'_, '_>, id: Id) {
    mark(
        lint,
        2027,
        Severity::Warning,
        id,
        "The quotes around this expansion end before it, so it is not quoted.",
    );
}

fn plain_text(text: &str, source: &str) -> bool {
    !matches!(text, "=" | ":" | "/")
        && !text.contains(['*', '?'])
        && (single(source) || !splits_text(text))
}

fn single(text: &str) -> bool {
    text.chars().nth(1).is_none()
}

fn splits_text(text: &str) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '+' | '!' | '@' | '[' | '{' | '}' | '“' | '”' | '‘' | '’' => return true,
            _ => {}
        }
    }
    false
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

fn array_part(tree: &Tree<'_>, part: &WordPart) -> bool {
    matches!(part, WordPart::Param(param) if every_element(tree, param))
}

pub(in crate::lint::checks) fn holds_array(tree: &Tree<'_>, word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Double(double) => double.parts.iter().any(|part| array_part(tree, part)),
        part => array_part(tree, part),
    })
}

fn joined(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let tree = lint.tree;
    let size: usize = word
        .parts
        .iter()
        .map(|part| double(part).map_or(1, <[WordPart]>::len))
        .sum();
    let size = size + usize::from(tree.parent(id).is_some_and(|id| named_argument(tree, id)));
    if size < 2 || !holds_array(lint.tree, word) {
        return;
    }
    let braces = brace_parts(word);
    let Some(first) = tree
        .children(id)
        .zip(&word.parts)
        .enumerate()
        .filter(|(at, _)| !braces.hold(*at))
        .flat_map(|(_, (part_id, part))| {
            let inner = double(part).map(|parts| tree.children(part_id).zip(parts));
            std::iter::once((part_id, part)).chain(inner.into_iter().flatten())
        })
        .find(|(_, part)| array_part(tree, part))
        .map(|(id, _)| id)
    else {
        return;
    };
    let splits = match context(tree, lint.shell, id) {
        Context::Argument | Context::CommandName | Context::Redirect => true,
        Context::Element => split_element(tree, lint.shell, id),
        _ => false,
    };
    if splits {
        mark(
            lint,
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
        Node::Assign(assign) if assigned_text(tree, assign, parent) => mark(
            lint,
            2124,
            Severity::Warning,
            id,
            "This joins all elements into one string. Assign an array, or use `*` instead of `@`.",
        ),
        Node::Test(_) => mark(
            lint,
            2199,
            Severity::Error,
            id,
            "All elements are joined into one string here. Use a loop, or `*` instead of `@`.",
        ),
        _ => {}
    }
}

fn bracket(lint: &mut Lint<'_, '_>, id: Id, args: &[Word]) {
    let tree = lint.tree;
    if !args.iter().any(|word| holds_array(tree, word)) {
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
            if args
                .get(at)
                .is_some_and(|word| holds_array(tree, word) && !(second.is_none() && is_glob(word)))
                && let Some(word) = ids.get(at)
            {
                mark(
                    lint,
                    2198,
                    Severity::Warning,
                    *word,
                    "`[` compares one value, not all elements. Use a loop, or `*` instead of `@`.",
                );
            }
        }
    }
}
