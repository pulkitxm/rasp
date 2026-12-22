use super::super::report::{Kind, report};
use super::super::tree;
use super::super::types::NameKind;
use super::super::{File, Violation};
use crate::ast::{Data, Id, UnaryOp};

const RULE: Kind = ("GuardLogStatement", 2);

fn guards(level: &str) -> Option<&'static str> {
    Some(match level {
        "trace" => "isTraceEnabled",
        "debug" => "isDebugEnabled",
        "info" => "isInfoEnabled|isLoggable",
        "warn" => "isWarnEnabled",
        "error" => "isErrorEnabled",
        "log" | "finest" | "finer" | "fine" | "warning" | "severe" => "isLoggable",
        _ => return None,
    })
}

pub fn unguarded(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::ExpressionStatement { expr } = node.data else {
            continue;
        };
        let call = tree::strip(file, expr);
        let Some((_, name, args)) = tree::called(file, call) else {
            continue;
        };
        if name != "log" && guards(name).is_none() || !tree::is_statement(file, id) {
            continue;
        }
        let (level, first) = if name == "log" {
            (first_level(file, args), 1)
        } else {
            (Some(name.to_owned()), 0)
        };
        if let Some(level) = level
            && let Some(guards) = guards(&level)
            && needs_guard(file, args, first)
            && !is_guarded(file, id, &level, guards)
        {
            let message = "Logger calls should be surrounded by log level guards.";
            report(file, found, RULE, tree::span(file, id), message);
        }
    }
}

fn first_level(file: &File<'_>, args: &[Id]) -> Option<String> {
    let first = tree::strip(file, *args.first()?);
    let (Data::Identifier { name } | Data::MemberSelect { name, .. }) = file.data(first) else {
        return None;
    };
    (is_reference(file, first) && file.types().is_a(first, "java.util.logging.Level"))
        .then(|| name.to_lowercase())
}

fn is_reference(file: &File<'_>, id: Id) -> bool {
    file.types().name_kind(id) == NameKind::Variable
}

fn needs_guard(file: &File<'_>, args: &[Id], first: usize) -> bool {
    let has_value = |arg: Id| file.types().constant(arg).is_some();
    let mut args = args.iter().skip(first);
    let Some(message) = args.next() else {
        return false;
    };
    !(is_direct(file, *message) || has_value(*message)) || !args.all(|arg| is_cheap(file, *arg))
}

fn is_cheap(file: &File<'_>, arg: Id) -> bool {
    let mut pending = vec![arg];
    while let Some(arg) = pending.pop() {
        if is_direct(file, arg) || file.types().constant(arg).is_some() {
            continue;
        }
        let arg = tree::strip(file, arg);
        if !file
            .types()
            .is_a(arg, "net.logstash.logback.argument.StructuredArgument")
        {
            return false;
        }
        if let Data::MethodInvocation { args, .. } | Data::NewClass { args, .. } = file.data(arg) {
            pending.extend(args);
        }
    }
    true
}

fn is_direct(file: &File<'_>, expr: Id) -> bool {
    let mut pending = vec![expr];
    while let Some(expr) = pending.pop() {
        let expr = tree::strip(file, expr);
        match file.data(expr) {
            Data::Literal { .. } | Data::Lambda { .. } => {}
            Data::Identifier { .. } => {
                if tree::is_super(file, expr)
                    || file.types().name_kind(expr) == NameKind::Unresolved
                {
                    return false;
                }
            }
            Data::MemberSelect { name, .. } if matches!(*name, "this" | "class") => {}
            Data::MemberSelect { expr: owner, .. } => {
                if tree::is_super(file, expr) {
                    return false;
                }
                match file.types().name_kind(expr) {
                    NameKind::Variable => {}
                    _ => return false,
                }
                if file.types().name_kind(*owner) != NameKind::Type {
                    pending.push(*owner);
                }
            }
            Data::MemberReference { expr, .. } => {
                if !is_type(file, *expr) {
                    pending.push(*expr);
                }
            }
            Data::ArrayAccess { expr, index } => pending.extend([*expr, *index]),
            _ => return false,
        }
    }
    true
}

fn is_type(file: &File<'_>, id: Id) -> bool {
    file.types().name_kind(id) == NameKind::Type
}

fn is_guarded(file: &File<'_>, statement: Id, level: &str, guards: &str) -> bool {
    let conditions = file
        .ancestors(statement)
        .filter_map(|above| match file.data(above) {
            Data::If { condition, .. } => Some(*condition),
            _ => None,
        });
    conditions
        .take(2)
        .any(|condition| has_guard(file, condition, level, guards))
        || has_early_exit(file, statement, level, guards)
}

fn has_guard(file: &File<'_>, condition: Id, level: &str, guards: &str) -> bool {
    let mut calls = tree::descendants(file, condition, false);
    calls.push(condition);
    calls.into_iter().any(|call| {
        let Some((_, name, args)) = tree::called(file, call) else {
            return false;
        };
        guards.contains(name)
            && (name != "isLoggable" || first_level(file, args).is_some_and(|own| own == level))
    })
}

fn has_early_exit(file: &File<'_>, statement: Id, level: &str, guards: &str) -> bool {
    let mut child = statement;
    for above in file.ancestors(statement) {
        if let Some(statements) = tree::block(file, above) {
            let start = file.ast[child].start;
            let before = statements
                .iter()
                .take_while(|other| file.ast[**other].start < start);
            for sibling in before {
                if let Data::If {
                    condition,
                    then,
                    otherwise: None,
                } = file.data(*sibling)
                    && matches!(
                        tree::stripped(file, *condition),
                        Data::Unary {
                            op: UnaryOp::Not,
                            ..
                        }
                    )
                    && exits(file, *then)
                    && has_guard(file, *condition, level, guards)
                {
                    return true;
                }
            }
        }
        child = above;
    }
    false
}

fn exits(file: &File<'_>, statement: Id) -> bool {
    let mut statement = statement;
    loop {
        match file.data(statement) {
            Data::Block { statements, .. } => match statements.last() {
                Some(last) => statement = *last,
                None => return false,
            },
            Data::Return { .. }
            | Data::Throw { .. }
            | Data::Continue { .. }
            | Data::Break { .. } => return true,
            _ => return false,
        }
    }
}
