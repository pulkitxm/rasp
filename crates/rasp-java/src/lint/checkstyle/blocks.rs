use super::Rule;
use super::indentation::mark;
use super::naming::declared_at;
use super::siblings::token_after_switch;
use super::whitespace::Sheet;
use crate::ast::{Class, ClassKind, Data, Id};
use crate::lint::{File, Finding};
use crate::token::TokenKind;
use std::collections::{HashMap, HashSet};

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
    Enum { members: bool, annotated: bool },
    Anonymous,
    Block,
    Chain { continued: bool },
    Catch { continued: bool },
    Do,
    Switch,
    SwitchExpression,
    Lambda,
    Instance,
    Case { first: bool },
}

struct Braces {
    id: Id,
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
        found.push(file.token_finding("NeedBraces", at, message));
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
        Data::DoWhile { .. } => Shape::Do,
        Data::Method(_)
        | Data::While { .. }
        | Data::For { .. }
        | Data::ForEach { .. }
        | Data::Synchronized { .. }
        | Data::Case { rule: true, .. } => Shape::Block,
        Data::If { otherwise, .. } => {
            let nested = otherwise.is_some()
                || file.parent(parent).is_some_and(|outer| {
                    matches!(file.data(outer), Data::If { otherwise, .. } if *otherwise == Some(parent))
                });
            if nested {
                Shape::Chain {
                    continued: otherwise.is_some_and(|otherwise| otherwise != id),
                }
            } else {
                Shape::Block
            }
        }
        Data::Try {
            catches,
            finally,
            block,
            ..
        } => {
            if catches.is_empty() && finally.is_none() {
                Shape::Block
            } else {
                Shape::Chain {
                    continued: *block == id,
                }
            }
        }
        Data::Catch { .. } => Shape::Catch {
            continued: file.parent(parent).is_some_and(|outer| {
                matches!(file.data(outer), Data::Try { catches, finally, .. }
                    if finally.is_some() || catches.last() != Some(&parent))
            }),
        },
        Data::Class(_) if is_static => Shape::Block,
        Data::Class(_) => Shape::Instance,
        Data::Lambda { .. } => Shape::Lambda,
        Data::Case { statements, .. } => Shape::Case {
            first: statements.first() == Some(&id),
        },
        _ => return None,
    })
}

fn braces(file: &File<'_>) -> Vec<Braces> {
    let mut all = Vec::new();
    let after = |id: Id| file.next(file.ast[id].end).map(|token| token.start);
    for (id, node) in file.nodes() {
        let (open, shape) = match &node.data {
            Data::Class(class) => {
                let shape = match class.kind {
                    ClassKind::Implicit => continue,
                    _ if class.name.is_empty() => Shape::Anonymous,
                    ClassKind::Enum => Shape::Enum {
                        annotated: is_annotated(file, class.modifiers),
                        members: class
                            .members
                            .iter()
                            .any(|member| !is_constant(file, *member)),
                    },
                    _ => Shape::Block,
                };
                (file.body_start(id), shape)
            }
            Data::Block { is_static, .. } => {
                let Some(shape) = block_shape(file, id, *is_static) else {
                    continue;
                };
                (file.body_start(id), shape)
            }
            Data::Switch { selector, .. } => (after(*selector), Shape::Switch),
            Data::SwitchExpression { selector, .. } => (after(*selector), Shape::SwitchExpression),
            _ => continue,
        };
        if let Some(open) = open
            && let Some(close) = file.previous(node.end)
            && close.kind == TokenKind::RightBrace
        {
            all.push(Braces {
                id,
                open,
                close: close.start,
                shape,
            });
        }
    }
    all
}

fn left_curly(file: &File<'_>, found: &mut Vec<Finding>) {
    let expressions: HashMap<u32, Id> = file
        .nodes()
        .filter_map(|(_, node)| match &node.data {
            Data::ExpressionStatement { expr } => Some((node.start, *expr)),
            _ => None,
        })
        .collect();
    let first_mark = |start: u32| {
        let expression = expressions.get(&start);
        expression.map_or(start, |expression| mark(file, *expression))
    };
    for Braces {
        id,
        open,
        close,
        shape,
    } in braces(file)
    {
        let line = file.line(open);
        let concise = close == open + 1;
        let own_line = file
            .previous(open)
            .is_none_or(|token| file.line(token.start) < line);
        let mut report = |rule, message: &str| {
            found.push(file.token_finding(rule, open, message.to_owned()));
        };
        match shape {
            Shape::Case { first } => {
                if !own_line && !concise && first {
                    report("LeftCurlyNl", "Put `{` on its own line");
                }
                continue;
            }
            Shape::Instance => continue,
            _ if own_line && !concise => {
                report("LeftCurlyEol", "Put `{` at the end of the previous line");
            }
            _ => {}
        }
        match shape {
            Shape::Enum {
                annotated: false, ..
            } => continue,
            Shape::Anonymous
                if !is_constant_body(file, id) && starts_with_initializer(file, id) =>
            {
                continue;
            }
            _ => {
                let inside = file.next(open + 1).filter(|token| token.start != close);
                let inside = inside.map(|token| first_mark(token.start));
                if inside.is_some_and(|at| file.line(at) == line) {
                    report("LeftCurlyEol", "Break the line after `{`");
                }
            }
        }
    }
}

fn is_constant_body(file: &File<'_>, class: Id) -> bool {
    let holder = file.ancestors(class).nth(1);
    holder.is_some_and(|holder| {
        matches!(file.data(holder), Data::Variable(variable)
            if variable.enum_constant && file.ast[holder].end == file.ast[class].end)
    })
}

fn starts_with_initializer(file: &File<'_>, class: Id) -> bool {
    let first = file.body_start(class).and_then(|open| file.next(open + 1));
    first.is_some_and(|token| token.kind == TokenKind::LeftBrace)
}

pub(super) fn right_curly(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut sheet = None;
    for Braces {
        id,
        open,
        close,
        shape,
    } in braces(file)
    {
        let before = file.previous(close);
        let next = file.next(close + 1);
        let same_line = next.is_some_and(|token| file.line(token.start) == file.line(close));
        let commented = next.is_some_and(|next| {
            let comments = &file.lexed.comments;
            let first = comments.partition_point(|comment| comment.start < close);
            comments.get(first).is_some_and(|comment| {
                comment.start < next.start
                    && (shape != Shape::Do || file.line(comment.start) == file.line(close))
            })
        });
        let (exempt, chained) = match shape {
            Shape::Lambda | Shape::Anonymous => continue,
            Shape::Catch { continued } => (false, continued),
            Shape::Chain { continued } => (continued && commented && close == open + 1, continued),
            Shape::Do => (before.is_some_and(|token| token.start == open), true),
            Shape::Switch | Shape::SwitchExpression => {
                let is_empty = before.is_some_and(|token| token.start == open);
                let is_split = file.line(file.ast[id].start) != file.line(close);
                (is_empty && is_split, false)
            }
            Shape::Enum { members, .. } => {
                let ended = before.is_none_or(|token| {
                    token.kind == TokenKind::Semicolon
                        || token.start == open && close > open + 1
                        || !file.single_comments(token.end, close).is_empty()
                });
                (!members && !ended, false)
            }
            Shape::Block | Shape::Instance | Shape::Case { .. } => (close == open + 1, false),
        };
        let mut continues = || {
            let sheet = sheet.get_or_insert_with(|| Sheet::new(file));
            token_after_switch(sheet, id).is_none_or(|next| file.line(next) != file.line(close))
        };
        let message = if !file.is_first_on_line(close) && !exempt {
            "Put `}` on its own line"
        } else if chained && !same_line && !commented {
            "Put `}` on the line of the next part of the statement"
        } else if !chained && same_line && !(shape == Shape::SwitchExpression && continues()) {
            "Break the line after `}`"
        } else {
            continue;
        };
        found.push(file.token_finding("GoogleRightCurly", close, message.to_owned()));
    }
}

fn is_annotated(file: &File<'_>, modifiers: Id) -> bool {
    matches!(file.data(modifiers), Data::Modifiers { annotations, .. } if !annotations.is_empty())
}

fn is_constant(file: &File<'_>, id: Id) -> bool {
    matches!(file.data(id), Data::Variable(variable) if variable.enum_constant)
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
        let comments = file.single_comments(body.start, body.end);
        let explained = comments.first().is_some_and(|comment| {
            let text = file.text(comment.start, comment.end);
            let content = text.trim_start_matches("//");
            let content = content.strip_prefix("/*").unwrap_or(content);
            let first = content.split(['\r', '\n']).find(|line| !line.is_empty());
            first.is_some_and(|line| line.contains(|c: char| c.is_ascii_alphanumeric() || c == '_'))
        });
        if !explained {
            let message = "Handle the exception, or say in a comment why it is ignored";
            found.push(file.token_finding("EmptyCatchBlock", body.start, message.to_owned()));
        }
    }
}

fn is_null(file: &File<'_>, label: Id) -> bool {
    let node = &file.ast[label];
    file.text(node.start, node.end) == "null"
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
                    || labels.first().is_some_and(|label| is_null(file, *label))
            }
            _ => false,
        });
        if !covered {
            let message = "Add a `default` to this switch".to_owned();
            found.push(file.token_finding("MissingSwitchDefault", node.start, message));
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

enum Event {
    Opening { context: Option<Id> },
    Arrow { context: Option<Id> },
    CallEnd { context: Option<Id> },
    Statement { start: u32, context: Option<Id> },
}

fn events(file: &File<'_>, contexts: &mut HashMap<Id, Option<Id>>) -> Vec<(u32, Event)> {
    let mut all = Vec::new();
    let mut inside_opening = HashSet::new();
    for (id, node) in file.nodes() {
        let parent = file.parent(id);
        let context = parent.and_then(|parent| match file.data(parent) {
            Data::Lambda { .. } => Some(parent),
            Data::Class(_) if !is_member_class(file, parent) && !is_constant_body(file, parent) => {
                Some(parent)
            }
            _ => contexts.get(&parent).copied().flatten(),
        });
        contexts.insert(id, context);
        let opening = match &node.data {
            Data::MethodInvocation { select, .. } if !is_constructor_call(file, *select) => {
                Some(node.start)
            }
            Data::Lambda { .. } => Some(node.start),
            Data::Class(_) if !is_member_class(file, id) && !is_constant_body(file, id) => {
                file.body_start(id)
            }
            _ => None,
        };
        let is_nested = parent.is_some_and(|parent| {
            inside_opening.contains(&parent)
                && !matches!(file.data(parent), Data::Lambda { .. } | Data::Class(_))
        });
        if is_nested || opening.is_some() {
            inside_opening.insert(id);
        }
        if let Some(at) = opening
            && !is_nested
        {
            all.push((at, Event::Opening { context }));
            if matches!(node.data, Data::MethodInvocation { .. }) {
                all.push((node.end - 1, Event::CallEnd { context }));
            }
        }
        if let Data::Case {
            rule: true,
            body: Some(body),
            ..
        } = &node.data
        {
            let at = file.ast[*body].start;
            all.push((at, Event::Arrow { context }));
        }
        let mut end = node.end;
        let start = match &node.data {
            Data::Throw { expr } => file.ast[*expr].start,
            Data::Case {
                rule: true,
                body: Some(body),
                ..
            } if file.ast[*body].data.is_expression() => {
                end = file.ast[*body].end;
                file.ast[*body].start
            }
            Data::Variable(_) if is_for_header(file, id) => continue,
            Data::Variable(_) if !parent.is_some_and(|parent| holds_variables(file, parent)) => {
                continue;
            }
            Data::ExpressionStatement { .. } if is_for_header(file, id) => continue,
            Data::Method(method) if method.body.is_some() => continue,
            Data::Variable(_) | Data::Method(_) => declared_at(file, id),
            Data::ExpressionStatement { .. }
            | Data::Return { .. }
            | Data::Break { .. }
            | Data::Continue { .. }
            | Data::Yield { .. }
            | Data::Assert { .. }
            | Data::Package { .. }
            | Data::Import { .. } => node.start,
            _ => continue,
        };
        if let Some(semicolon) = terminator(file, end) {
            let start = first_operand(file, start);
            all.push((semicolon, Event::Statement { start, context }));
        }
    }
    all.sort_by_key(|(at, _)| *at);
    all
}

fn first_operand(file: &File<'_>, start: u32) -> u32 {
    let mut at = start;
    while let Some(token) = file.next(at)
        && matches!(file.token_text(token), "++" | "--" | "new")
        && let Some(operand) = file.next(token.end)
    {
        at = operand.start;
    }
    at
}

fn holds_variables(file: &File<'_>, parent: Id) -> bool {
    matches!(
        file.data(parent),
        Data::Class(_) | Data::Block { .. } | Data::Case { .. }
    )
}

#[derive(Default)]
struct Ends {
    last: Option<u32>,
    before: Option<u32>,
    opened: Option<u32>,
}

fn is_constructor_call(file: &File<'_>, select: Id) -> bool {
    matches!(file.data(select), Data::Identifier { name } | Data::MemberSelect { name, .. }
        if matches!(*name, "this" | "super"))
}

fn one_statement_per_line(file: &File<'_>, found: &mut Vec<Finding>) {
    statements_per_line(file, true, found);
}

pub(super) fn statements_per_line(
    file: &File<'_>,
    counts_resources: bool,
    found: &mut Vec<Finding>,
) {
    let mut report = |at: u32| {
        let message = "Put each statement on its own line".to_owned();
        found.push(file.token_finding("OneStatementPerLine", at, message));
    };
    let mut contexts = HashMap::new();
    let mut ends: HashMap<Option<Id>, Ends> = HashMap::new();
    for (at, event) in events(file, &mut contexts) {
        match event {
            Event::Opening { context } => {
                let ends = ends.entry(context).or_default();
                ends.before = ends.last;
                ends.opened = ends.last;
            }
            Event::Arrow { context } => {
                let ends = ends.entry(context).or_default();
                ends.before = ends.last;
            }
            Event::CallEnd { context } => {
                let ends = ends.entry(context).or_default();
                ends.before = ends.opened;
            }
            Event::Statement { start, context } => {
                let line = file.line(at);
                let own = ends.entry(context).or_default();
                if own.before == Some(file.line(start)) {
                    report(start);
                }
                own.before = Some(line);
                let mut outer = Some(context);
                while let Some(context) = outer {
                    ends.entry(context).or_default().last = Some(line);
                    outer = context.map(|id| contexts.get(&id).copied().flatten());
                }
            }
        }
    }
    for (id, node) in file.nodes() {
        match &node.data {
            Data::Try { resources, .. } if counts_resources => {
                let mut previous = None;
                for resource in resources {
                    let node = &file.ast[*resource];
                    let start = declared_at(file, *resource);
                    let line = file.line(start);
                    if matches!(node.data, Data::Variable(_)) && previous == Some(line) {
                        report(start);
                    }
                    if matches!(node.data, Data::Variable(_)) {
                        previous = Some(file.line(node.end));
                    }
                }
            }
            Data::Class(class) => {
                let is_named = is_member_class(file, id) || is_constant_body(file, id);
                for member in &class.members {
                    if follows_body(file, class, *member, is_named) {
                        report(declared_at(file, *member));
                    }
                }
            }
            Data::CompilationUnit {
                package,
                imports,
                types: list,
                ..
            } => {
                let first = list.first();
                let head = imports.last().or(package.as_ref()).zip(first);
                let pairs = list
                    .windows(2)
                    .filter_map(|pair| pair.first().zip(pair.last()));
                for (before, after) in head.into_iter().chain(pairs) {
                    if matches!(file.data(*after), Data::Class(_)) {
                        declared_after(file, *before, *after, &mut report);
                    }
                }
            }
            Data::Block {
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
    let start = file.ast[after].start;
    let end = file.ast[before].end.saturating_sub(1);
    if file.line(end) == file.line(start) {
        report(start);
    }
}

fn follows_body(file: &File<'_>, class: &Class<'_>, member: Id, is_named: bool) -> bool {
    let node = &file.ast[member];
    let Some(before) = file.previous(node.start) else {
        return false;
    };
    if file.line(before.start) != file.line(node.start) {
        return false;
    }
    let is_unbraced = match &node.data {
        Data::Class(_) => return true,
        Data::Variable(variable) => !variable.enum_constant,
        Data::Method(method) => method.body.is_none(),
        _ => false,
    };
    let ends_before = |id: &Id| {
        let counts = match file.data(*id) {
            Data::Class(_) => true,
            Data::Method(method) => !method.constructor,
            _ => false,
        };
        counts && file.ast[*id].end == before.end
    };
    is_named
        && is_unbraced
        && before.kind == TokenKind::RightBrace
        && class.members.iter().any(ends_before)
}

fn fall_through(file: &File<'_>, found: &mut Vec<Finding>) {
    falls_through(file, false, &says_fall_through, found);
}

pub(super) fn falls_through(
    file: &File<'_>,
    checks_last: bool,
    relieves: &dyn Fn(&str) -> bool,
    found: &mut Vec<Finding>,
) {
    for (_, node) in file.nodes() {
        let (Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. }) = &node.data else {
            continue;
        };
        for (index, before) in cases.iter().enumerate() {
            let after = cases.get(index + 1);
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
            let (at, next) = match after {
                Some(after) => (file.ast[*after].start, file.ast[*after].start),
                None if checks_last => (first_label(file, cases, index), node.end - 1),
                None => continue,
            };
            if !leaves(file, *last, (true, true), &mut Known::default())
                && !is_relieved(file, next, relieves)
            {
                let message =
                    "The case before this one falls through, end it or say so in a comment";
                found.push(file.token_finding("FallThrough", at, message.to_owned()));
            }
        }
    }
}

fn first_label(file: &File<'_>, cases: &[Id], last: usize) -> u32 {
    let before = cases.get(..last).unwrap_or_default().iter().rev();
    let empty = before.take_while(
        |case| matches!(file.data(**case), Data::Case { statements, .. } if statements.is_empty()),
    );
    let first = cases.get(last - empty.count());
    first.map_or(0, |first| file.ast[*first].start)
}

fn is_true(file: &File<'_>, id: Id) -> bool {
    let node = &file.ast[id];
    matches!(node.data, Data::Literal { .. }) && file.text(node.start, node.end) == "true"
}

fn is_endless(file: &File<'_>, condition: Id) -> bool {
    match file.data(condition) {
        Data::Parenthesized { expr } => is_true(file, *expr),
        _ => is_true(file, condition),
    }
}

fn has_label<'s>(label: Option<&'s str>, labels: &HashSet<&'s str>) -> bool {
    label.is_some_and(|label| !labels.contains(label))
}

#[derive(Default)]
struct Known<'s> {
    labels: HashSet<&'s str>,
    loops: HashMap<(Id, usize), bool>,
}

fn leaves<'s>(
    file: &File<'s>,
    id: Id,
    (by_break, by_continue): (bool, bool),
    known: &mut Known<'s>,
) -> bool {
    let by = (by_break, by_continue);
    let mut id = id;
    loop {
        let (body, endless) = match file.data(id) {
            Data::Return { .. } | Data::Throw { .. } | Data::Yield { .. } => return true,
            Data::Break { label } => return by_break || has_label(*label, &known.labels),
            Data::Continue { label } => return by_continue || has_label(*label, &known.labels),
            Data::Block { statements, .. } => match statements.last() {
                Some(last) => {
                    id = *last;
                    continue;
                }
                None => return false,
            },
            Data::If {
                then, otherwise, ..
            } => {
                let is_enough = is_in_an_endless_loop(file, id);
                let is_left = leaves(file, *then, by, known);
                if is_left && is_enough {
                    return true;
                }
                match otherwise {
                    Some(otherwise) if is_left || is_enough => id = *otherwise,
                    _ => return false,
                }
                continue;
            }
            Data::Synchronized { block: next, .. } => {
                id = *next;
                continue;
            }
            Data::Labeled { label, body } => {
                _ = known.labels.insert(*label);
                id = *body;
                continue;
            }
            Data::Try {
                block,
                catches,
                finally,
                ..
            } => {
                let mut leaves = |id: Id| leaves(file, id, by, known);
                return finally.is_some_and(&mut leaves)
                    || (leaves(*block)
                        && catches.iter().all(|catch| match file.data(*catch) {
                            Data::Catch { block, .. } => leaves(*block),
                            _ => false,
                        }));
            }
            Data::Switch { cases, .. } => {
                let mut is_open = true;
                return cases.iter().all(|case| match file.data(*case) {
                    Data::Case {
                        rule: false,
                        statements,
                        ..
                    } => {
                        is_open = statements.is_empty();
                        let last = statements.last();
                        last.is_none_or(|last| leaves(file, *last, (false, by_continue), known))
                    }
                    _ => false,
                }) && !is_open;
            }
            Data::While { condition, body } | Data::DoWhile { body, condition } => {
                (*body, is_endless(file, *condition))
            }
            Data::For {
                condition, body, ..
            } => (*body, condition.is_none_or(|one| is_true(file, one))),
            Data::ForEach { body, .. } => (*body, false),
            _ => return false,
        };
        let key = (id, known.labels.len());
        if let Some(answer) = known.loops.get(&key) {
            return *answer;
        }
        let answer = endless && !leaves(file, body, (true, false), known)
            || leaves(file, body, (false, false), known);
        _ = known.loops.insert(key, answer);
        return answer;
    }
}

fn is_in_an_endless_loop(file: &File<'_>, id: Id) -> bool {
    let Some(outer) = file.parent(id) else {
        return false;
    };
    let is_else =
        matches!(file.data(outer), Data::If { otherwise: Some(other), .. } if *other == id);
    if is_else {
        return false;
    }
    let Some(above) = file.parent(outer) else {
        return false;
    };
    match file.data(above) {
        Data::While { condition, .. } | Data::DoWhile { condition, .. } => {
            is_endless(file, *condition)
        }
        Data::For { condition, .. } => condition.is_none_or(|one| is_true(file, one)),
        _ => false,
    }
}

fn is_relieved(file: &File<'_>, next: u32, relieves: &dyn Fn(&str) -> bool) -> bool {
    let start = file.previous(next).map_or(0, |token| token.end);
    let comments = file.single_comments(start, next);
    let Some(line) = comments.last().map(|comment| file.line(comment.start)) else {
        return false;
    };
    comments
        .iter()
        .filter(|comment| file.line(comment.start) == line)
        .any(|comment| {
            let text = file.text(comment.start + 2, comment.end);
            let is_block = file.text(comment.start, comment.end).starts_with("/*");
            let end = if is_block { "*/" } else { "" };
            relieves(text.strip_suffix(end).unwrap_or(text))
        })
}

fn says_fall_through(text: &str) -> bool {
    text.match_indices("fall").any(|(at, word)| {
        let rest = &text[at + word.len()..];
        let rest = rest.strip_prefix('s').unwrap_or(rest);
        let rest = rest.strip_prefix([' ', '-']).unwrap_or(rest);
        rest.starts_with("thru") || rest.starts_with("through")
    })
}
