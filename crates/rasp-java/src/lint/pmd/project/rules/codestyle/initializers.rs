use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;

const DIMENSIONS: Kind = ("CStyleArrayDeclaration", 3);
const INITIALIZER: Kind = ("UseShortArrayInitializer", 3);

fn has_trailing_dimensions(file: &File<'_>, id: Id, ty: Option<Id>) -> bool {
    let (name, _) = tree::name_span(file, id);
    ty.is_some_and(|ty| tree::written_type(file, ty, name) != ty)
}

pub(super) fn trailing_dimensions(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, node) in file.nodes() {
            let span = match &node.data {
                Data::Variable(variable) if has_trailing_dimensions(file, id, variable.ty) => {
                    tree::declared_span(file, id)
                }
                Data::Method(method) if has_trailing_dimensions(file, id, method.return_type) => {
                    tree::name_span(file, id)
                }
                _ => continue,
            };
            let message = "Use Java-style array declarations instead of C-style array declarations";
            report(file, found, DIMENSIONS, span, message);
        }
    })
}

pub(super) fn long_arrays(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (_, variable) in tree::variables(file) {
            let (Some(ty), Some(init)) = (variable.ty, variable.init) else {
                continue;
            };
            let init = tree::strip(file, init);
            let is_long = matches!(
                file.data(init),
                Data::NewArray {
                    ty: Some(_),
                    initializers: Some(_),
                    ..
                }
            );
            if is_long && matches!(file.data(ty), Data::ArrayType { .. }) && !is_generic(file, ty) {
                let message = "Array initialization can be written shorter";
                report(
                    file,
                    found,
                    INITIALIZER,
                    tree::location(file, init),
                    message,
                );
            }
        }
    })
}

fn is_generic(file: &File<'_>, mut ty: Id) -> bool {
    loop {
        ty = match file.data(ty) {
            Data::ArrayType { element } => *element,
            Data::AnnotatedType { ty, .. } => *ty,
            Data::ParameterizedType { args, .. } => {
                return args.iter().any(|arg| match file.data(*arg) {
                    Data::Wildcard { bound, .. } => {
                        bound.is_some_and(|bound| is_class(file, bound))
                    }
                    _ => is_class(file, *arg),
                });
            }
            _ => return false,
        }
    }
}

fn is_class(file: &File<'_>, ty: Id) -> bool {
    match file.data(ty) {
        Data::Identifier { .. } | Data::MemberSelect { .. } | Data::ParameterizedType { .. } => {
            true
        }
        Data::AnnotatedType { ty, .. } => is_class(file, *ty),
        _ => false,
    }
}
