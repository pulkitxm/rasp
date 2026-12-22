use crate::ast::{Data, Id};
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};

const BRACES: Kind = ("ControlStatementBraces", 3);
const EMPTY: Kind = ("EmptyControlStatement", 3);
const RETURN: Kind = ("UnnecessaryReturn", 3);
const SEMICOLON: Kind = ("UnnecessarySemicolon", 3);
const WHILE: Kind = ("ForLoopShouldBeWhileLoop", 3);

pub fn braces(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_block = |id: Id| matches!(file.data(id), Data::Block { .. });
    let message = "This statement should have braces";
    for (id, node) in file.nodes() {
        match &node.data {
            Data::While { body, .. }
            | Data::DoWhile { body, .. }
            | Data::For { body, .. }
            | Data::ForEach { body, .. }
                if !is_block(*body) =>
            {
                report(file, found, BRACES, tree::span(file, id), message);
            }
            Data::If {
                then, otherwise, ..
            } => {
                for branch in std::iter::once(*then).chain(*otherwise) {
                    if !is_block(branch) && !matches!(file.data(branch), Data::If { .. }) {
                        report(file, found, BRACES, tree::location(file, branch), message);
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_empty(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Block { statements, .. } => statements.is_empty(),
        Data::EmptyStatement => true,
        _ => false,
    }
}

fn is_unused_name(name: &str) -> bool {
    name.starts_with("ignored") || name.starts_with("unused") || name == "_"
}

pub fn empty_control_statement(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let span = tree::span(file, id);
        let (message, span) = match &node.data {
            Data::Synchronized { block, .. } if is_empty(file, *block) => {
                ("Empty synchronized statement", tree::location(file, id))
            }
            Data::Switch { cases, .. } if cases.is_empty() => {
                ("Empty switch statement", tree::location(file, id))
            }
            Data::Block { statements, .. } if statements.is_empty() => match parent(file, id) {
                Some(Data::Block { .. }) => ("Empty block", span),
                Some(Data::Class(_)) => ("Empty initializer statement", span),
                _ => continue,
            },
            Data::If {
                then, otherwise, ..
            } => {
                if let Some(otherwise) = otherwise.filter(|branch| is_empty(file, *branch)) {
                    let span = tree::span(file, otherwise);
                    report(file, found, EMPTY, span, "Empty else statement");
                }
                if !is_empty(file, *then) {
                    continue;
                }
                ("Empty if statement", span)
            }
            Data::While { body, .. } if is_empty(file, *body) => ("Empty while statement", span),
            Data::For { body, .. } if is_empty(file, *body) => ("Empty for statement", span),
            Data::DoWhile { body, .. } if is_empty(file, *body) => {
                ("Empty do..while statement", span)
            }
            Data::ForEach { variable, body, .. } if is_empty(file, *body) => {
                let named = tree::variable(file, *variable);
                if named.is_some_and(|variable| is_unused_name(variable.name)) {
                    continue;
                }
                ("Empty foreach statement", span)
            }
            Data::Try {
                resources,
                block,
                finally,
                ..
            } => {
                if let Some(finally) = finally.filter(|finally| is_empty(file, *finally)) {
                    let (start, end) = tree::span(file, finally);
                    let start = file.previous(start).map_or(start, |token| token.start);
                    report(file, found, EMPTY, (start, end), "Empty finally clause");
                }
                if is_empty(file, *block) {
                    empty_try(file, found, span, resources);
                }
                continue;
            }
            _ => continue,
        };
        report(file, found, EMPTY, span, message);
    }
}

fn parent<'f, 's>(file: &'f File<'s>, id: Id) -> Option<&'f Data<'s>> {
    file.parent(id).map(|above| file.data(above))
}

fn empty_try(file: &File<'_>, found: &mut Vec<Violation>, span: Span, resources: &[Id]) {
    if resources.is_empty() {
        report(file, found, EMPTY, span, "Empty try body");
        return;
    }
    for (index, resource) in resources.iter().enumerate() {
        let Some(variable) = tree::variable(file, *resource) else {
            if let Some(path) = simple_path(file, *resource) {
                let message =
                    format!("Empty try-with-resources statement. Should be written {path}.close()");
                report(file, found, EMPTY, span, message);
                return;
            }
            continue;
        };
        let is_used = resources.iter().skip(index + 1).any(|later| {
            let is_use = |id: &Id| matches!(file.data(*id), Data::Identifier { name } if *name == variable.name);
            is_use(later) || tree::descendants(file, *later, true).iter().any(is_use)
        });
        if is_used {
            return;
        }
        if !is_unused_name(variable.name) {
            let message = "Empty try-with-resources statement. Rename the resource to `ignored`, `unused` or `_` (Java 22+).";
            report(file, found, EMPTY, span, message);
            return;
        }
    }
}

fn simple_path(file: &File<'_>, mut id: Id) -> Option<String> {
    let mut names = Vec::new();
    loop {
        match tree::stripped(file, id) {
            Data::Identifier { name } => {
                names.push(*name);
                names.reverse();
                return Some(names.join("."));
            }
            Data::MemberSelect { expr, name } => {
                names.push(*name);
                id = *expr;
            }
            _ => return None,
        }
    }
}

pub fn for_as_while(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        if let Data::For {
            init,
            condition: Some(_),
            update,
            ..
        } = &node.data
            && init.is_empty()
            && update.is_empty()
        {
            let message = "This for loop could be simplified to a while loop";
            report(file, found, WHILE, tree::span(file, id), message);
        }
    }
}

pub fn unnecessary_return(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut ends = vec![true; file.ast.len()];
    for (id, node) in file.nodes() {
        let Some(above) = file.parent(id) else {
            continue;
        };
        let before = ends.get(above.0 as usize).copied().unwrap_or(true);
        let last = |list: &[Id]| list.last() == Some(&id);
        let ends_here = match file.data(above) {
            Data::Class(_) | Data::Method(_) | Data::Lambda { .. } => true,
            Data::Block { statements, .. } => before && last(statements),
            Data::While { .. }
            | Data::DoWhile { .. }
            | Data::For { .. }
            | Data::ForEach { .. }
            | Data::SwitchExpression { .. } => false,
            Data::Switch { cases, .. } => {
                let arrow = matches!(node.data, Data::Case { rule: true, .. });
                before && (arrow || last(cases))
            }
            Data::Case {
                rule, statements, ..
            } => before && (*rule || last(statements)),
            _ => before,
        };
        if let Some(slot) = ends.get_mut(id.0 as usize) {
            *slot = ends_here;
        }
        if ends_here && matches!(node.data, Data::Return { expr: None }) {
            let span = tree::span(file, id);
            report(file, found, RETURN, span, "Unnecessary return statement");
        }
    }
}

pub fn unnecessary_semicolon(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Unnecessary semicolon";
    for (id, node) in file.nodes() {
        let gaps = match &node.data {
            Data::EmptyStatement => {
                if matches!(parent(file, id), Some(Data::Block { .. })) {
                    report(file, found, SEMICOLON, tree::span(file, id), message);
                }
                continue;
            }
            Data::Class(class) => tree::empty_declarations(file, id, class),
            Data::CompilationUnit { .. } => {
                let mut items = Vec::new();
                node.data.children(&mut |child| {
                    if !matches!(file.data(child), Data::EmptyStatement) {
                        items.push(child);
                    }
                });
                let end = file.lexed.tokens.last().map_or(node.end, |token| token.end);
                tree::semicolons(file, (node.start, end), &items)
            }
            _ => continue,
        };
        for span in gaps {
            report(file, found, SEMICOLON, span, message);
        }
    }
}
