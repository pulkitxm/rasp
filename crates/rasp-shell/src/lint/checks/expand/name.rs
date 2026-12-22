use super::super::super::flow::plain;
use super::super::super::tree::{Id, Tree};
use super::super::super::words::{closes_test, is_name};
use super::flat::{Unit, continued, ends_in_class, flat, has_glob};
use super::{Lint, Severity, mark, word_span};
use crate::ast::{CallExpr, Command, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Command(Command::Call(call)) = tree.node(id) {
            called(lint, id, call);
        }
    }
}

pub(in super::super) fn name_index(tree: &Tree<'_>, id: Id, call: &CallExpr) -> usize {
    let first = |word: &Word| match word.parts.first() {
        Some(WordPart::Lit(lit)) => Some(lit.value.clone()),
        _ => None,
    };
    let mut timed = call.assigns.is_empty()
        && tree
            .parent(id)
            .and_then(|stmt| tree.parent(stmt))
            .is_some_and(|id| matches!(tree.node(id), Node::Command(Command::Time(_))));
    let mut options = true;
    for (at, word) in call.args.iter().enumerate() {
        let text = first(word).unwrap_or_default();
        if text == "time" && word.parts.len() == 1 {
            timed = true;
            options = true;
            continue;
        }
        let flag = options && text.starts_with('-');
        options = flag;
        let assigns = text.split_once('=').is_some_and(|(name, _)| is_name(name));
        if !timed || !(flag || assigns) {
            return at;
        }
    }
    0
}

fn in_test(tree: &Tree<'_>, id: Id, call: &CallExpr) -> bool {
    let closes = |call: &CallExpr| call.args.last().and_then(plain).is_some_and(closes_test);
    let binary = |id: Id| match tree.node(id) {
        Node::Command(Command::Binary(cmd)) => matches!(cmd.op, Token::AndAnd | Token::OrOr),
        _ => false,
    };
    if !closes(call) {
        return false;
    }
    let mut inside = false;
    let mut around = tree
        .ancestors(id)
        .filter(|id| !matches!(tree.node(*id), Node::Stmt(_)));
    let mut top = id;
    while let Some(next) = around.next().filter(|id| binary(*id)) {
        top = next;
        inside = true;
    }
    if !inside {
        return false;
    }
    let Some(first) = tree.within(top).find(
        |id| matches!(tree.node(*id), Node::Command(cmd) if !matches!(cmd, Command::Binary(_))),
    ) else {
        return false;
    };
    matches!(
        tree.node(first),
        Node::Command(Command::Call(call))
            if first != id && call.args.first().and_then(plain) == Some("[") && !closes(call)
    )
}

fn called(lint: &mut Lint<'_, '_>, id: Id, call: &CallExpr) {
    if in_test(lint.tree, id, call) {
        return;
    }
    let mut words = lint.tree.words(id).skip(name_index(lint.tree, id, call));
    let Some((name_id, name)) = words.next() else {
        return;
    };
    let units = flat(name);
    if units.first() == Some(&Unit::Char('!')) || whole_text(name) == "//" {
        return;
    }
    if matches!(units.first(), Some(Unit::Char('-') | Unit::Escaped('-')))
        && call.assigns.is_empty()
    {
        mark(
            lint,
            2215,
            Severity::Warning,
            name_id,
            "This option is run as a command. Check for a line break or a missing command before it.",
        );
    }
    let element = nested_element(&units);
    let negated =
        matches!(name.parts.first(), Some(WordPart::Glob(glob)) if glob.op == Token::GlobExcl);
    if has_glob(name) && !element && !negated {
        mark(
            lint,
            2211,
            Severity::Warning,
            name_id,
            "The shell expands this pattern and runs the first file that matches.",
        );
    }
    let bare = leads(lint.tree, id, call);
    if !ends_in_class(&units) {
        last_letter(lint, (name_id, name), bare);
    }
}

fn leads(tree: &Tree<'_>, id: Id, call: &CallExpr) -> bool {
    let start = tree.span(id).0;
    call.assigns.is_empty()
        && !tree.parent(id).is_some_and(|stmt| {
            tree.children(stmt)
                .any(|id| matches!(tree.node(id), Node::Redirect(_)) && tree.span(id).0 < start)
        })
}

pub(in super::super) fn command_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    let (start, stop) = tree.span(id);
    let skipped = match tree.node(id) {
        Node::Command(Command::Call(call)) => name_index(tree, id, call),
        _ => 0,
    };
    let start = tree.words(id).nth(skipped).map_or(start, |(word, _)| {
        let named = word_span(tree, word).0;
        if skipped > 0 {
            named
        } else {
            start + (named - tree.span(word).0)
        }
    });
    let stop = tree
        .words(id)
        .last()
        .map_or(stop, |(word, _)| word_span(tree, word).1);
    tree.parent(id)
        .into_iter()
        .flat_map(|stmt| tree.children(stmt))
        .filter(|id| matches!(tree.node(*id), Node::Redirect(_)))
        .map(|id| (tree.span(id).0, continued(tree, tree.span(id).1)))
        .fold((start, stop), |all, next| {
            (all.0.min(next.0), all.1.max(next.1))
        })
}

fn nested_element(units: &[Unit]) -> bool {
    let Some(at) = units.iter().position(|unit| *unit == Unit::Char('=')) else {
        return false;
    };
    let left = units.get(..at).unwrap_or_default();
    let left = left.strip_suffix(&[Unit::Char('+')]).unwrap_or(left);
    let mut index = left
        .iter()
        .skip_while(|unit| matches!(unit, Unit::Char(c) if c.is_alphanumeric() || *c == '_'));
    left.first() != Some(&Unit::Char('['))
        && index.next() == Some(&Unit::Char('['))
        && left.last() == Some(&Unit::Char(']'))
        && {
            let mut last = &Unit::Char('[');
            index.all(|unit| {
                let joined = *last != Unit::Char(']') || *unit == Unit::Char('[');
                last = unit;
                joined
            })
        }
}

fn empty(part: &WordPart) -> bool {
    match part {
        WordPart::Single(single) => single.value.is_empty(),
        WordPart::Double(double) => double
            .parts
            .iter()
            .all(|part| matches!(part, WordPart::Lit(lit) if lit.value.is_empty())),
        _ => false,
    }
}

fn last_char(word: &Word) -> Option<char> {
    let part = word.parts.iter().rfind(|part| !empty(part))?;
    match part {
        WordPart::Lit(_) => {
            let units = flat(word);
            let skipped = word
                .parts
                .iter()
                .rev()
                .take_while(|part| empty(part))
                .count();
            match units.get(..units.len() - skipped)?.last()? {
                Unit::Char(c) | Unit::Escaped(c) => Some(*c),
                _ => None,
            }
        }
        WordPart::Single(single) => single.value.chars().last(),
        WordPart::Double(double) => match double.parts.last()? {
            WordPart::Lit(lit) => lit.value.chars().last(),
            _ => None,
        },
        _ => None,
    }
}

fn whole_text(word: &Word) -> String {
    let mut text = String::new();
    for part in &word.parts {
        match part {
            WordPart::Lit(lit) => text.push_str(&lit.value),
            WordPart::Single(single) => text.push_str(&single.value),
            WordPart::Double(double) => {
                for part in &double.parts {
                    match part {
                        WordPart::Lit(lit) => text.push_str(&lit.value),
                        _ => text.push('$'),
                    }
                }
            }
            _ => text.push('$'),
        }
    }
    text
}

fn last_letter(lint: &mut Lint<'_, '_>, (id, word): (Id, &Word), bare: bool) {
    let Some(last) = last_char(word) else {
        return;
    };
    let text = whole_text(word);
    if last == '/' {
        if text == "[/" {
            return;
        }
        mark(
            lint,
            2287,
            Severity::Error,
            id,
            "This command name ends with `/`, so it is a directory.",
        );
        return;
    }
    let odd = matches!(
        last,
        '.' | ','
            | '#'
            | '%'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '<'
            | '>'
            | '\''
            | '"'
            | '\\'
            | ' '
    );
    let plain = matches!(word.parts.as_slice(), [WordPart::Lit(_)]) && bare && text == "["
        || matches!(word.parts.as_slice(), [WordPart::Lit(lit)] if lit.value == "\\ ");
    if odd && !plain && !matches!(text.as_str(), "." | "\\." | " " | "[.") {
        mark(
            lint,
            2288,
            Severity::Warning,
            id,
            "This command name ends with a punctuation mark. Check that it is a name.",
        );
    }
}
