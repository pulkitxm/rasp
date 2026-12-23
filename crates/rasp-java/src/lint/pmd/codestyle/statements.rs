use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::comments;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};

const BRACES: Kind = ("ControlStatementBraces", 3);
const EMPTY: Kind = ("EmptyControlStatement", 3);
const RETURN: Kind = ("UnnecessaryReturn", 3);
const SEMICOLON: Kind = ("UnnecessarySemicolon", 3);
const WHILE: Kind = ("ForLoopShouldBeWhileLoop", 3);

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
#[derive(Clone, Copy)]
struct Braces {
    chained_ifs: bool,
    single_ifs: bool,
    whiles: bool,
    fors: bool,
    do_whiles: bool,
    cases: bool,
    empty_loops: bool,
}

const DEFAULT: Braces = Braces {
    chained_ifs: true,
    single_ifs: true,
    whiles: true,
    fors: true,
    do_whiles: true,
    cases: false,
    empty_loops: false,
};

pub(super) fn braces(file: &File<'_>, found: &mut Vec<Violation>) {
    unbraced(file, DEFAULT, found);
}

pub(crate) fn braces_required(options: &mut Options<'_>) -> Check {
    let checked = Braces {
        chained_ifs: options.flag("checkIfElseStmt", true),
        single_ifs: options.flag("checkSingleIfStmt", true),
        whiles: options.flag("checkWhileStmt", true),
        fors: options.flag("checkForStmt", true),
        do_whiles: options.flag("checkDoWhileStmt", true),
        cases: options.flag("checkCaseStmt", false),
        empty_loops: options.flag("allowEmptyLoop", false),
    };
    Box::new(move |file, found| unbraced(file, checked, found))
}

fn is_block(file: &File<'_>, id: Id) -> bool {
    matches!(file.data(id), Data::Block { .. })
}

fn unbraced(file: &File<'_>, checked: Braces, found: &mut Vec<Violation>) {
    let is_allowed = |body: Id| {
        is_block(file, body)
            || checked.empty_loops && matches!(file.data(body), Data::EmptyStatement)
    };
    let message = "This statement should have braces";
    for (id, node) in file.nodes() {
        let is_missing = match &node.data {
            Data::While { body, .. } => checked.whiles && !is_allowed(*body),
            Data::DoWhile { body, .. } => checked.do_whiles && !is_allowed(*body),
            Data::For { body, .. } | Data::ForEach { body, .. } => {
                checked.fors && !is_allowed(*body)
            }
            Data::Case {
                rule: false,
                statements,
                ..
            } => checked.cases && has_unbraced_statements(file, statements),
            Data::If {
                then, otherwise, ..
            } if checked.chained_ifs => {
                let is_chained = || matches!(parent(file, id), Some(Data::If { .. }));
                if checked.single_ifs || otherwise.is_some() || is_chained() {
                    for branch in std::iter::once(*then).chain(*otherwise) {
                        if !is_block(file, branch) && !matches!(file.data(branch), Data::If { .. })
                        {
                            report(file, found, BRACES, tree::location(file, branch), message);
                        }
                    }
                }
                false
            }
            _ => false,
        };
        if is_missing {
            report(file, found, BRACES, tree::span(file, id), message);
        }
    }
}

fn has_unbraced_statements(file: &File<'_>, statements: &[Id]) -> bool {
    match statements {
        [] => false,
        [only] => !is_block(file, *only),
        _ => true,
    }
}

fn is_empty(file: &File<'_>, id: Id, allows_comments: bool) -> bool {
    match file.data(id) {
        Data::Block { statements, .. } => {
            statements.is_empty()
                && !(allows_comments && comments::in_block(file, tree::span(file, id)))
        }
        Data::EmptyStatement => true,
        _ => false,
    }
}

fn is_unused_name(name: &str) -> bool {
    name.starts_with("ignored") || name.starts_with("unused") || name == "_"
}

pub(super) fn empty_control_statement(file: &File<'_>, found: &mut Vec<Violation>) {
    empty(file, false, found);
}

pub(crate) fn empty_bodies(options: &mut Options<'_>) -> Check {
    let allows_comments = options.flag("allowCommentedBlocks", false);
    Box::new(move |file, found| empty(file, allows_comments, found))
}

fn empty(file: &File<'_>, allows_comments: bool, found: &mut Vec<Violation>) {
    let is_empty = |id: Id| is_empty(file, id, allows_comments);
    for (id, node) in file.nodes() {
        if !matches!(
            &node.data,
            Data::Synchronized { .. }
                | Data::Switch { .. }
                | Data::Block { .. }
                | Data::If { .. }
                | Data::While { .. }
                | Data::For { .. }
                | Data::DoWhile { .. }
                | Data::ForEach { .. }
                | Data::Try { .. }
        ) {
            continue;
        }
        let span = tree::span(file, id);
        let (message, span) = match &node.data {
            Data::Synchronized { block, .. } if is_empty(*block) => {
                ("Empty synchronized statement", tree::location(file, id))
            }
            Data::Switch { cases, .. } if cases.is_empty() => {
                ("Empty switch statement", tree::location(file, id))
            }
            Data::Block { .. } if is_empty(id) => match parent(file, id) {
                Some(Data::Block { .. }) => ("Empty block", span),
                Some(Data::Class(_)) => ("Empty initializer statement", span),
                _ => continue,
            },
            Data::If {
                then, otherwise, ..
            } => {
                if let Some(otherwise) = otherwise.filter(|branch| is_empty(*branch)) {
                    let span = tree::span(file, otherwise);
                    report(file, found, EMPTY, span, "Empty else statement");
                }
                if !is_empty(*then) {
                    continue;
                }
                ("Empty if statement", span)
            }
            Data::While { body, .. } if is_empty(*body) => ("Empty while statement", span),
            Data::For { body, .. } if is_empty(*body) => ("Empty for statement", span),
            Data::DoWhile { body, .. } if is_empty(*body) => ("Empty do..while statement", span),
            Data::ForEach { variable, body, .. } if is_empty(*body) => {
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
                if let Some(finally) = finally.filter(|finally| is_empty(*finally)) {
                    let (start, end) = tree::span(file, finally);
                    let start = file.previous(start).map_or(start, |token| token.start);
                    report(file, found, EMPTY, (start, end), "Empty finally clause");
                }
                if is_empty(*block) {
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

pub(super) fn for_as_while(file: &File<'_>, found: &mut Vec<Violation>) {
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

pub(super) fn unnecessary_return(file: &File<'_>, found: &mut Vec<Violation>) {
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

pub(super) fn unnecessary_semicolon(file: &File<'_>, found: &mut Vec<Violation>) {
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
