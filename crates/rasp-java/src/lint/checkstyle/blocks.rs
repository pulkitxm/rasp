use super::Rule;
use crate::ast::{ClassKind, Data, Id};
use crate::lint::{File, Finding};
use crate::token::TokenKind;
use std::collections::HashMap;

pub(super) const RULES: &[Rule] = &[
    need_braces,
    left_curly,
    right_curly,
    empty_catch,
    missing_switch_default,
    one_statement_per_line,
    fall_through,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Class,
    Enum,
    Anonymous,
    Block,
    Rule,
    Chain,
    Switch,
    Lambda,
    Instance,
    CaseBlock,
}

struct Braces {
    open: u32,
    close: u32,
    shape: Shape,
}

fn is_block(file: &File<'_>, id: Id) -> bool {
    matches!(file.data(id), Data::Block { .. })
}

fn need_braces(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut report = |at: u32, word: &str| {
        let message = format!("Put braces around the body of `{word}`");
        found.push(file.finding("NeedBraces", at, message));
    };
    for (_, node) in file.nodes() {
        let (word, body) = match &node.data {
            Data::If {
                then, otherwise, ..
            } => {
                if let Some(otherwise) = *otherwise
                    && !is_block(file, otherwise)
                    && !matches!(file.data(otherwise), Data::If { .. })
                    && let Some(word) = file.previous(file.ast[otherwise].start)
                {
                    report(word.start, "else");
                }
                ("if", *then)
            }
            Data::While { body, .. } => ("while", *body),
            Data::DoWhile { body, .. } => ("do", *body),
            Data::For { body, .. } | Data::ForEach { body, .. } => ("for", *body),
            _ => continue,
        };
        if !is_block(file, body) {
            report(node.start, word);
        }
    }
}

fn block_shape(file: &File<'_>, id: Id, is_static: bool) -> Option<Shape> {
    let parent = file.parent(id)?;
    Some(match file.data(parent) {
        Data::Method(_)
        | Data::While { .. }
        | Data::DoWhile { .. }
        | Data::For { .. }
        | Data::ForEach { .. }
        | Data::Synchronized { .. } => Shape::Block,
        Data::If { otherwise, .. } => {
            let nested = otherwise.is_some()
                || file.parent(parent).is_some_and(|outer| {
                    matches!(file.data(outer), Data::If { otherwise, .. } if *otherwise == Some(parent))
                });
            if nested { Shape::Chain } else { Shape::Block }
        }
        Data::Try { .. } | Data::Catch { .. } => Shape::Chain,
        Data::Class(_) if is_static => Shape::Block,
        Data::Class(_) => Shape::Instance,
        Data::Lambda { .. } => Shape::Lambda,
        Data::Case { rule: true, .. } => Shape::Rule,
        Data::Case { statements, .. } if statements.first() == Some(&id) => Shape::CaseBlock,
        _ => return None,
    })
}

fn braces(file: &File<'_>) -> Vec<Braces> {
    let mut all = Vec::new();
    for (id, node) in file.nodes() {
        let (open, shape) = match &node.data {
            Data::Class(class) => {
                let shape = match class.kind {
                    ClassKind::Implicit => continue,
                    ClassKind::Enum => Shape::Enum,
                    _ if class.name.is_empty() => Shape::Anonymous,
                    _ => Shape::Class,
                };
                (file.body_start(id), shape)
            }
            Data::Block { is_static, .. } => {
                let Some(shape) = block_shape(file, id, *is_static) else {
                    continue;
                };
                (file.body_start(id), shape)
            }
            Data::Switch { selector, .. } | Data::SwitchExpression { selector, .. } => (
                file.next(file.ast[*selector].end).map(|token| token.start),
                Shape::Switch,
            ),
            _ => continue,
        };
        if let Some(open) = open
            && let Some(close) = file.previous(node.end)
            && close.kind == TokenKind::RightBrace
        {
            all.push(Braces {
                open,
                close: close.start,
                shape,
            });
        }
    }
    all
}

fn left_curly(file: &File<'_>, found: &mut Vec<Finding>) {
    for Braces { open, close, shape } in braces(file) {
        if shape == Shape::CaseBlock {
            if !file.is_first_on_line(open) {
                let message = "Put `{` on its own line".to_owned();
                found.push(file.finding("LeftCurlyNl", open, message));
            }
            continue;
        }
        if shape == Shape::Instance {
            continue;
        }
        let line = file.line(open);
        let inside = file.next(open + 1).filter(|token| token.start != close);
        let concise = close == open + 1;
        let message = if file.is_first_on_line(open) && !concise {
            "Put `{` at the end of the previous line"
        } else if inside.is_some_and(|token| file.line(token.start) == line) && shape != Shape::Enum
        {
            "Break the line after `{`"
        } else {
            continue;
        };
        found.push(file.finding("LeftCurlyEol", open, message.to_owned()));
    }
}

fn right_curly(file: &File<'_>, found: &mut Vec<Finding>) {
    for Braces { open, close, shape } in braces(file) {
        if matches!(shape, Shape::Lambda | Shape::Anonymous | Shape::CaseBlock) {
            continue;
        }
        let next = file.next(close + 1);
        let same_line = next.filter(|token| file.line(token.start) == file.line(close));
        let continues = next.is_some_and(|token| {
            matches!(
                file.token_text(token),
                "else" | "catch" | "finally" | "while"
            )
        });
        let concise = close == open + 1 && !matches!(shape, Shape::Chain | Shape::Switch);
        let message = if !file.is_first_on_line(close) && !concise {
            "Put `}` on its own line"
        } else if continues && shape == Shape::Chain {
            if same_line.is_some() {
                continue;
            }
            "Put `}` on the line of the next part of the statement"
        } else if same_line.is_some() && !continues {
            "Break the line after `}`"
        } else {
            continue;
        };
        found.push(file.finding("GoogleRightCurly", close, message.to_owned()));
    }
}

fn empty_catch(file: &File<'_>, found: &mut Vec<Finding>) {
    for (_, node) in file.nodes() {
        let Data::Catch { block, .. } = &node.data else {
            continue;
        };
        let body = &file.ast[*block];
        if !matches!(&body.data, Data::Block { statements, .. } if statements.is_empty()) {
            continue;
        }
        let explained = file
            .text(body.start, body.end)
            .contains(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if !explained {
            let message = "Handle the exception, or say in a comment why it is ignored";
            found.push(file.finding("EmptyCatchBlock", body.start, message.to_owned()));
        }
    }
}

fn missing_switch_default(file: &File<'_>, found: &mut Vec<Finding>) {
    for (_, node) in file.nodes() {
        let Data::Switch { cases, .. } = &node.data else {
            continue;
        };
        let covered = cases.iter().any(|case| match file.data(*case) {
            Data::Case { labels, .. } => {
                labels.is_empty()
                    || labels
                        .iter()
                        .any(|label| !matches!(file.data(*label), Data::ConstantCaseLabel { .. }))
            }
            _ => false,
        });
        if !covered {
            let message = "Add a `default` to this switch".to_owned();
            found.push(file.finding("MissingSwitchDefault", node.start, message));
        }
    }
}

fn terminator(file: &File<'_>, end: u32) -> Option<u32> {
    [file.previous(end), file.next(end)]
        .into_iter()
        .flatten()
        .find(|token| token.kind == TokenKind::Semicolon)
        .map(|token| token.start)
}

fn is_for_header(file: &File<'_>, id: Id) -> bool {
    file.parent(id)
        .is_some_and(|parent| match file.data(parent) {
            Data::For { init, update, .. } => init.contains(&id) || update.contains(&id),
            Data::ForEach { variable, .. } => *variable == id,
            _ => false,
        })
}

fn is_member_class(file: &File<'_>, id: Id) -> bool {
    !matches!(file.data(id), Data::Class(class) if class.name.is_empty())
}

fn statements(file: &File<'_>) -> Vec<(u32, u32, u32, Option<Id>)> {
    let mut all = Vec::new();
    let mut contexts: HashMap<Id, Option<Id>> = HashMap::new();
    for (id, node) in file.nodes() {
        let parent = file.parent(id);
        let context = parent.and_then(|parent| match file.data(parent) {
            Data::Lambda { .. } => Some(parent),
            Data::Class(_) if !is_member_class(file, parent) => Some(parent),
            _ => contexts.get(&parent).copied().flatten(),
        });
        contexts.insert(id, context);
        let start = match &node.data {
            Data::Throw { expr } => file.ast[*expr].start,
            Data::Variable(variable) if variable.enum_constant => continue,
            Data::Variable(_) if is_for_header(file, id) => continue,
            Data::Variable(_) if !parent.is_some_and(|parent| holds_variables(file, parent)) => {
                continue;
            }
            Data::ExpressionStatement { .. } if is_for_header(file, id) => continue,
            Data::Method(method) if method.body.is_some() => continue,
            Data::Variable(_)
            | Data::Method(_)
            | Data::ExpressionStatement { .. }
            | Data::Return { .. }
            | Data::Break { .. }
            | Data::Continue { .. }
            | Data::Yield { .. }
            | Data::Assert { .. }
            | Data::Package { .. }
            | Data::Import { .. } => node.start,
            _ => continue,
        };
        if let Some(semicolon) = terminator(file, node.end) {
            all.push((semicolon, start, node.start, context));
        }
    }
    all.sort_unstable_by_key(|(semicolon, ..)| *semicolon);
    all
}

fn holds_variables(file: &File<'_>, parent: Id) -> bool {
    matches!(
        file.data(parent),
        Data::Class(_) | Data::Block { .. } | Data::Case { .. }
    )
}

fn one_statement_per_line(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut report = |at: u32| {
        let message = "Put each statement on its own line".to_owned();
        found.push(file.finding("OneStatementPerLine", at, message));
    };
    let mut last: HashMap<Option<Id>, u32> = HashMap::new();
    for (semicolon, at, start, context) in statements(file) {
        let previous = last.insert(context, file.line(semicolon));
        if previous == Some(file.line(start)) {
            report(at);
        }
    }
    for (_, node) in file.nodes() {
        match &node.data {
            Data::Try { resources, .. } => {
                let mut previous = None;
                for resource in resources {
                    let node = &file.ast[*resource];
                    let line = file.line(node.start);
                    if matches!(node.data, Data::Variable(_)) && previous == Some(line) {
                        report(node.start);
                    }
                    previous = matches!(node.data, Data::Variable(_)).then(|| file.line(node.end));
                }
            }
            Data::Class(class) => {
                for pair in class.members.windows(2) {
                    if let [before, after] = pair {
                        declared_after(file, *before, *after, &mut report);
                    }
                }
            }
            Data::CompilationUnit { types: list, .. }
            | Data::Block {
                statements: list, ..
            } => {
                for pair in list.windows(2) {
                    if let [before, after] = pair
                        && matches!(file.data(*after), Data::Class(_))
                    {
                        declared_after(file, *before, *after, &mut report);
                    }
                }
            }
            _ => {}
        }
    }
}

fn declared_after(file: &File<'_>, before: Id, after: Id, report: &mut dyn FnMut(u32)) {
    let counts = match file.data(after) {
        Data::Class(_) => true,
        Data::Variable(_) => matches!(file.data(before), Data::Class(_) | Data::Method(_)),
        _ => false,
    };
    let start = file.ast[after].start;
    let end = file.ast[before].end.saturating_sub(1);
    if counts && file.line(end) == file.line(start) {
        report(start);
    }
}

fn fall_through(file: &File<'_>, found: &mut Vec<Finding>) {
    for (_, node) in file.nodes() {
        let (Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. }) = &node.data else {
            continue;
        };
        for pair in cases.windows(2) {
            let [before, after] = pair else { continue };
            let Data::Case {
                rule: false,
                statements,
                ..
            } = file.data(*before)
            else {
                continue;
            };
            let Some(last) = statements.last() else {
                continue;
            };
            let next = file.ast[*after].start;
            if !leaves(file, *last, true, true) && !says_fall_through(file, next) {
                let message =
                    "The case before this one falls through, end it or say so in a comment";
                found.push(file.finding("FallThrough", next, message.to_owned()));
            }
        }
    }
}

fn is_endless(file: &File<'_>, condition: Option<Id>) -> bool {
    condition.is_none_or(|condition| {
        let mut condition = condition;
        if let Data::Parenthesized { expr } = file.data(condition) {
            condition = *expr;
        }
        let node = &file.ast[condition];
        matches!(node.data, Data::Literal { .. }) && file.text(node.start, node.end) == "true"
    })
}

fn ends_in_break(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Break { .. } => true,
        Data::Block { statements, .. } => statements
            .last()
            .is_some_and(|last| ends_in_break(file, *last)),
        Data::If { then, .. } => ends_in_break(file, *then),
        _ => false,
    }
}

fn leaves(file: &File<'_>, id: Id, by_break: bool, by_continue: bool) -> bool {
    let mut id = id;
    loop {
        let (body, endless) = match file.data(id) {
            Data::Return { .. } | Data::Throw { .. } | Data::Yield { .. } => return true,
            Data::Break { .. } => return by_break,
            Data::Continue { .. } => return by_continue,
            Data::Block { statements, .. } => match statements.last() {
                Some(last) => {
                    id = *last;
                    continue;
                }
                None => return false,
            },
            Data::If {
                then,
                otherwise: Some(otherwise),
                ..
            } => {
                if !leaves(file, *then, by_break, by_continue) {
                    return false;
                }
                id = *otherwise;
                continue;
            }
            Data::Synchronized { block: next, .. } | Data::Labeled { body: next, .. } => {
                id = *next;
                continue;
            }
            Data::Try {
                block,
                catches,
                finally,
                ..
            } => {
                let leaves = |id: Id| leaves(file, id, by_break, by_continue);
                return finally.is_some_and(leaves)
                    || (leaves(*block)
                        && catches.iter().all(|catch| match file.data(*catch) {
                            Data::Catch { block, .. } => leaves(*block),
                            _ => false,
                        }));
            }
            Data::Switch { cases, .. } => {
                let mut groups = 0;
                return cases.iter().all(|case| match file.data(*case) {
                    Data::Case {
                        rule: false,
                        statements,
                        ..
                    } => statements.last().is_none_or(|last| {
                        groups += 1;
                        leaves(file, *last, false, by_continue)
                    }),
                    _ => false,
                }) && groups > 0;
            }
            Data::While { condition, body } | Data::DoWhile { body, condition } => {
                (*body, is_endless(file, Some(*condition)))
            }
            Data::For {
                condition, body, ..
            } => (*body, is_endless(file, *condition)),
            Data::ForEach { body, .. } => (*body, false),
            _ => return false,
        };
        return if endless {
            !ends_in_break(file, body)
        } else {
            leaves(file, body, false, false)
        };
    }
}

fn says_fall_through(file: &File<'_>, next: u32) -> bool {
    let start = file.previous(next).map_or(0, |token| token.end);
    let comments = &file.lexed.comments;
    let first = comments.partition_point(|comment| comment.start < start);
    let last = comments.partition_point(|comment| comment.start < next);
    let comments = &comments[first..last];
    let Some(line) = comments.last().map(|comment| file.line(comment.start)) else {
        return false;
    };
    comments
        .iter()
        .filter(|comment| file.line(comment.start) == line)
        .any(|comment| {
            let text = file.text(comment.start, comment.end);
            text.match_indices("fall").any(|(at, word)| {
                let rest = &text[at + word.len()..];
                let rest = rest.strip_prefix('s').unwrap_or(rest);
                let rest = rest.strip_prefix([' ', '-']).unwrap_or(rest);
                rest.starts_with("thru") || rest.starts_with("through")
            })
        })
}
