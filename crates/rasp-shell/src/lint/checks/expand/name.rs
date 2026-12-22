use super::super::super::flow::plain;
use super::super::super::shell::Shell;
use super::super::super::tree::{Id, Tree};
use super::super::super::words::{is_name, param_name};
use super::array::every_element;
use super::flat::{Unit, ends_in_class, flat, has_glob, piece};
use super::{Lint, Severity};
use crate::ast::{CallExpr, Command, ParamExp, ParamPrefix, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Call(call)) => called(lint, id, call),
            Node::Command(Command::Decl(_)) => {
                let first = tree
                    .children(id)
                    .find(|id| matches!(tree.node(*id), Node::Assign(_)))
                    .and_then(|assign| tree.words(assign).next());
                if let Some((word_id, word)) = first {
                    compared(lint, id, word_id, word);
                }
            }
            _ => {}
        }
    }
}

fn name_index(tree: &Tree<'_>, id: Id, call: &CallExpr) -> usize {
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
    let closes = |call: &CallExpr| call.args.last().and_then(plain) == Some("]");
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
    let second = words.next();
    let units = flat(name);
    if units.first() == Some(&Unit::Char('!')) || whole_text(name) == "//" {
        return;
    }
    if matches!(units.first(), Some(Unit::Char('-') | Unit::Escaped('-')))
        && call.assigns.is_empty()
    {
        lint.at(
            2215,
            Severity::Warning,
            name_id,
            "This option is run as a command. Check for a line break or a missing command before it.",
        );
    }
    let element = nested_element(&units);
    if !element {
        assigned(lint, name_id, name, &units);
    }
    let negated = matches!(name.parts.first(), Some(WordPart::Glob(_)));
    if has_glob(name) && !element && !negated {
        lint.at(
            2211,
            Severity::Warning,
            name_id,
            "The shell expands this pattern and runs the first file that matches.",
        );
    }
    if !ends_in_class(&units) {
        last_letter(lint, name_id, name);
    }
    if units.as_slice() != [Unit::Char('[')]
        && let Some((word_id, word)) = second
    {
        compared(lint, id, word_id, word);
    }
}

pub(super) fn command_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    let (start, stop) = tree.span(id);
    let skipped = match tree.node(id) {
        Node::Command(Command::Call(call)) => name_index(tree, id, call),
        _ => 0,
    };
    let start = tree
        .words(id)
        .nth(skipped)
        .filter(|_| skipped > 0)
        .map_or(start, |(word, _)| tree.span(word).0);
    tree.parent(id)
        .into_iter()
        .flat_map(|stmt| tree.children(stmt))
        .filter(|id| matches!(tree.node(*id), Node::Redirect(_)))
        .map(|id| tree.span(id))
        .fold((start, stop), |all, next| {
            (all.0.min(next.0), all.1.max(next.1))
        })
}

fn compared(lint: &mut Lint<'_, '_>, id: Id, word_id: Id, word: &Word) {
    let tree = lint.tree;
    let Some(WordPart::Lit(_)) = word.parts.first() else {
        return;
    };
    let Some(first) = tree.children(word_id).next() else {
        return;
    };
    let found = piece(tree, tree.span(word_id).0, first);
    if found.text.starts_with("====") {
        return;
    }
    if found.text.starts_with("==") {
        lint.span(
            2284,
            Severity::Error,
            command_span(tree, id),
            "This runs a command with `==` as an argument. Use `[ a = b ]` to compare.",
        );
    } else if found.text.starts_with('=') {
        lint.span(
            2283,
            Severity::Error,
            found.span,
            "Remove the spaces around `=` to assign, or use `[ ]` to compare.",
        );
    }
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

fn last_char(word: &Word) -> Option<char> {
    match word.parts.last()? {
        WordPart::Lit(_) => match flat(word).last()? {
            Unit::Char(c) | Unit::Escaped(c) => Some(*c),
            _ => None,
        },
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

fn last_letter(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let Some(last) = last_char(word) else {
        return;
    };
    if last == '/' {
        lint.at(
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
    let text = whole_text(word);
    let plain = matches!(word.parts.as_slice(), [WordPart::Lit(_)]) && text == "[";
    if odd && !plain && !matches!(text.as_str(), "." | "\\." | " ") && !text.contains(['\t', '\n'])
    {
        lint.at(
            2288,
            Severity::Warning,
            id,
            "This command name ends with a punctuation mark. Check that it is a name.",
        );
    }
}

enum Target {
    Variable,
    Script,
    Other,
    Broken,
}

fn assigned(lint: &mut Lint<'_, '_>, id: Id, word: &Word, units: &[Unit]) {
    let equals = |unit: &Unit| matches!(unit, Unit::Char('=') | Unit::Escaped('='));
    let escaped = units.iter().find(|unit| equals(unit)) == Some(&Unit::Escaped('='));
    let Some(at) = units.iter().position(equals) else {
        return;
    };
    let followed = units.get(at + 1).is_some_and(equals);
    if at == 0 {
        if !(followed && units.get(at + 2).is_some_and(equals)) {
            lint.at(
                2275,
                Severity::Error,
                id,
                "This line starts with `=`. Check for a name or a line break that is missing.",
            );
        }
        return;
    }
    if followed {
        return;
    }
    let left = units.get(..at).unwrap_or_default();
    let first = lint.tree.children(id).next().unwrap_or(id);
    match target(word, left) {
        Target::Variable => lint.at(
            2281,
            Severity::Error,
            first,
            "Remove the `$` before the name to assign a value to it.",
        ),
        Target::Script if lint.shell == Shell::Sh => {
            let place = if matches!(left.first(), Some(Unit::Part(_))) {
                first
            } else {
                id
            };
            lint.at(
                2280,
                Severity::Error,
                place,
                "The name of the script cannot be changed with an assignment.",
            );
        }
        target if escaped || matches!(target, Target::Broken) => lint.at(
            2276,
            Severity::Error,
            id,
            "This runs a command, because the text before `=` is not a variable name.",
        ),
        _ => {}
    }
}

fn target(word: &Word, left: &[Unit]) -> Target {
    let append = left.last() == Some(&Unit::Char('+'));
    let name = left
        .get(..left.len().saturating_sub(usize::from(append)))
        .unwrap_or_default();
    if let [Unit::Part(at)] = name
        && let Some(WordPart::Param(param)) = word.parts.get(*at)
    {
        return variable(param);
    }
    if left.first() == Some(&Unit::Char('-')) && !append {
        return Target::Other;
    }
    if let Some(Unit::Char(c)) = left.first()
        && c.is_ascii_digit()
    {
        return match name {
            _ if append => Target::Broken,
            [Unit::Char('0')] => Target::Script,
            _ if name.iter().all(
                |unit| matches!(unit, Unit::Char(c) if c.is_ascii_alphanumeric() || *c == '_'),
            ) =>
            {
                Target::Other
            }
            _ => Target::Broken,
        };
    }
    if composed(word, left) {
        Target::Other
    } else {
        Target::Broken
    }
}

fn variable(param: &ParamExp) -> Target {
    if matches!(param.prefix, ParamPrefix::Length) || param_name(param) == Some("#") {
        return Target::Broken;
    }
    let plain = matches!(param.prefix, ParamPrefix::None)
        && param.exp.is_none()
        && param.repl.is_none()
        && param.slice.is_none();
    match param_name(param) {
        Some("0") if plain => Target::Script,
        Some(name) if plain && is_name(name) => Target::Variable,
        _ => Target::Other,
    }
}

fn composed(word: &Word, left: &[Unit]) -> bool {
    let letter = |unit: &Unit| matches!(unit, Unit::Char(c) if c.is_alphanumeric() || *c == '_');
    let mut parts = left.splitn(2, |unit| *unit == Unit::Char('+'));
    let start = parts.next().unwrap_or_default();
    let rest = parts.next().unwrap_or_default();
    !start.is_empty()
        && rest.iter().all(letter)
        && start.iter().all(|unit| match unit {
            Unit::Part(at) => word.parts.get(*at).is_some_and(joins),
            unit => letter(unit),
        })
}

fn joins(part: &WordPart) -> bool {
    match part {
        WordPart::Param(param) => !every_element(param),
        WordPart::Single(single) => single.dollar,
        WordPart::Double(double) => double.dollar,
        WordPart::Cmd(_) | WordPart::Arithm(_) | WordPart::Proc(_) => true,
        WordPart::Lit(_) | WordPart::Glob(_) => false,
    }
}
