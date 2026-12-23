use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::{Options, Pattern};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, Violation, comments};

const EMPTY: Kind = ("EmptyCatchBlock", 3);
const GENERIC: Kind = ("AvoidCatchingGenericException", 3);
const FINALLY: Kind = ("ReturnFromFinallyBlock", 3);
const THROWABLE: Kind = ("DoNotExtendJavaLangThrowable", 3);
const INSTANCEOF: Kind = ("AvoidInstanceofChecksInCatchClause", 3);

pub(super) fn extends_throwable(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, class) in tree::classes(file) {
        if let Some(ty) = class
            .extends
            .filter(|ty| is_exactly(file, *ty, "java.lang.Throwable"))
        {
            let message = "Exceptions should not extend java.lang.Throwable";
            report(file, found, THROWABLE, tree::span(file, ty), message);
        }
    }
}

pub(super) fn empty_catch(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Catch { param, block } = node.data else {
            continue;
        };
        let is_ignored = tree::variable(file, param)
            .is_some_and(|param| matches!(param.name, "ignored" | "expected"));
        if !is_ignored {
            report_empty(file, id, block, found);
        }
    }
}

fn report_empty(file: &File<'_>, id: Id, block: Id, found: &mut Vec<Violation>) {
    if tree::block(file, block).is_some_and(<[_]>::is_empty) {
        let message = "Avoid empty catch blocks";
        report(file, found, EMPTY, tree::span(file, id), message);
    }
}

pub(crate) fn empty_catches(options: &mut Options<'_>) -> Check {
    let allows_comments = options.flag("allowCommentedBlocks", false);
    let ignored = options.pattern("allowExceptionNameRegex", "^(ignored|expected)$");
    Box::new(move |file, found| uncommented(file, allows_comments, &ignored, found))
}

fn uncommented(
    file: &File<'_>,
    allows_comments: bool,
    ignored: &Pattern,
    found: &mut Vec<Violation>,
) {
    for (id, node) in file.nodes() {
        let Data::Catch { param, block } = node.data else {
            continue;
        };
        let is_ignored = tree::variable(file, param).is_some_and(|param| ignored.finds(param.name));
        let is_commented = || allows_comments && comments::in_block(file, tree::span(file, block));
        if !is_ignored && !is_commented() {
            report_empty(file, id, block, found);
        }
    }
}

pub(super) fn instanceof_in_catch(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_catch = |_, data: &Data<'_>| matches!(data, Data::Catch { .. });
    let mut nearest = None;
    for (_, node) in file.nodes() {
        let Data::InstanceOf { expr, target } = node.data else {
            continue;
        };
        let Data::Identifier { name } = tree::stripped(file, expr) else {
            continue;
        };
        let nearest = nearest.get_or_insert_with(|| tree::nearest(file, is_catch));
        let mut around = tree::lookup(nearest, target);
        while let Some(catch) = around {
            let is_caught = matches!(file.data(catch), Data::Catch { param, .. }
                if tree::variable(file, *param).is_some_and(|param| param.name == *name));
            if is_caught {
                report_types(file, found, target);
                break;
            }
            around = file
                .parent(catch)
                .and_then(|above| tree::lookup(nearest, above));
        }
    }
}

fn report_types(file: &File<'_>, found: &mut Vec<Violation>, target: Id) {
    let mut pending = vec![target];
    while let Some(id) = pending.pop() {
        let (ty, args) = match file.data(id) {
            Data::ParameterizedType { ty, args } => (*ty, args.as_slice()),
            _ => (id, &[][..]),
        };
        match file.data(ty) {
            data @ (Data::Identifier { name } | Data::MemberSelect { name, .. }) => {
                if let Data::MemberSelect { expr, .. } = data
                    && is_class(file, *expr)
                {
                    pending.push(*expr);
                }
                pending.extend(args.first());
                let message = format!(
                    "An instanceof check is being performed on the caught exception. Create a separate catch clause for {name}."
                );
                report(file, found, INSTANCEOF, tree::span(file, id), message);
            }
            Data::BindingPattern { variable } => {
                pending.extend(tree::variable(file, *variable).and_then(|variable| variable.ty));
            }
            Data::DeconstructionPattern {
                deconstructor,
                patterns,
            } => {
                pending.push(*deconstructor);
                pending.extend(patterns);
            }
            Data::AnnotatedType { ty, .. } => pending.push(*ty),
            Data::ArrayType { element } => pending.push(*element),
            Data::Wildcard { bound, .. } => pending.extend(*bound),
            _ => {}
        }
    }
}

fn is_class(file: &File<'_>, qualifier: Id) -> bool {
    let types = file.types();
    let ty = types.type_of(qualifier);
    let is_package = types.is_unresolved(ty)
        && types
            .canonical_name(ty)
            .is_none_or(|name| is_path(file, qualifier, &name));
    types.class_of(ty).is_some() && !is_package
}

fn is_path(file: &File<'_>, mut id: Id, mut path: &str) -> bool {
    while let Data::MemberSelect { expr, name } = file.data(id) {
        let Some((before, last)) = path.rsplit_once('.') else {
            return false;
        };
        if last != *name {
            return false;
        }
        (id, path) = (*expr, before);
    }
    matches!(file.data(id), Data::Identifier { name } if *name == path)
}

pub(super) fn return_from_finally(file: &File<'_>, found: &mut Vec<Violation>) {
    if !file.nodes().any(|(_, node)| {
        matches!(
            node.data,
            Data::Try {
                finally: Some(_),
                ..
            }
        )
    }) {
        return;
    }
    let mut states = vec![(false, false); file.ast.len()];
    for (id, node) in file.nodes() {
        let Some(above) = file.parent(id) else {
            continue;
        };
        let (mut in_finally, mut is_hidden) =
            states.get(above.0 as usize).copied().unwrap_or_default();
        is_hidden |= in_finally
            && match &node.data {
                Data::Method(method) => !method.constructor,
                Data::Lambda { .. } => true,
                _ => false,
            };
        in_finally |= matches!(file.data(above), Data::Try { finally, .. } if *finally == Some(id));
        if let Some(state) = states.get_mut(id.0 as usize) {
            *state = (in_finally, is_hidden);
        }
        if in_finally && !is_hidden && matches!(node.data, Data::Return { .. }) {
            let message = "Avoid returning from a finally block";
            report(file, found, FINALLY, tree::span(file, id), message);
        }
    }
}

pub(super) fn caught_generic(file: &File<'_>, found: &mut Vec<Violation>) {
    caught(file, &["java.lang.Throwable", "java.lang.Error"], found);
}

pub(crate) fn generic_catches(options: &mut Options<'_>) -> Check {
    let names = options.words(
        "typesThatShouldNotBeCaught",
        "java.lang.NullPointerException,java.lang.Exception,java.lang.RuntimeException,java.lang.Throwable,java.lang.Error",
    );
    Box::new(move |file, found| {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        caught(file, &names, found);
    })
}

fn caught(file: &File<'_>, names: &[&str], found: &mut Vec<Violation>) {
    let is_generic = |ty: Id| names.iter().any(|name| is_exactly(file, ty, name));
    for (_, node) in file.nodes() {
        let Data::Catch { param, .. } = node.data else {
            continue;
        };
        let Some(ty) = tree::variable(file, param).and_then(|param| param.ty) else {
            continue;
        };
        let types = match file.data(ty) {
            Data::UnionType { alternatives } => alternatives.as_slice(),
            _ => &[ty],
        };
        for ty in types.iter().filter(|ty| is_generic(**ty)) {
            let name = tree::simple_name(file, *ty).unwrap_or_default();
            let message = format!("Avoid catching {name} in try-catch block");
            report(file, found, GENERIC, tree::span(file, *ty), message);
        }
    }
}
