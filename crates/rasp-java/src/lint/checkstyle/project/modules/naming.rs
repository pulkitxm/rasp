mod abbreviation;
mod abstract_class;
pub(super) mod scope;

use super::super::options::Options;
use super::super::source::{Found, Source};
use super::super::{Build, Check};
use crate::lint::checkstyle::tree::{Kind, Ref};
use scope::{Access, Allowed, access, is_field, is_implicit_constant, is_overridden};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AbbreviationAsWordInName", abbreviation::build),
    ("AbstractClassName", abstract_class::build),
    ("CatchParameterName", catch_parameter),
    ("ClassTypeParameterName", |options| {
        type_parameter(options, Kind::ClassDef)
    }),
    ("ConstantName", constant),
    ("IllegalIdentifierName", illegal_identifier),
    ("InterfaceTypeParameterName", |options| {
        type_parameter(options, Kind::InterfaceDef)
    }),
    ("LambdaParameterName", lambda_parameter),
    ("LocalFinalVariableName", local_final_variable),
    ("LocalVariableName", local_variable),
    ("MemberName", member),
    ("MethodName", method),
    ("MethodTypeParameterName", |options| {
        type_parameter(options, Kind::MethodDef)
    }),
    ("PackageName", package),
    ("ParameterName", parameter),
    ("PatternVariableName", pattern_variable),
    ("RecordComponentName", record_component),
    ("RecordTypeParameterName", |options| {
        type_parameter(options, Kind::RecordDef)
    }),
    ("StaticVariableName", static_variable),
    ("TypeName", type_name),
];

const CAMEL: &str = "^[a-z][a-zA-Z0-9]*$";
const CAMEL_OR_UNNAMED: &str = "^([a-z][a-zA-Z0-9]*|_)$";

fn names(
    options: &mut Options<'_>,
    format: &'static str,
    is_checked: impl Fn(&Source<'_, '_>, Ref) -> bool + Send + Sync + 'static,
) -> Check {
    let format = options.pattern("format", format);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !is_checked(source, at) {
                continue;
            }
            let Some(name) = source.child(at, Kind::Ident) else {
                continue;
            };
            if !format.finds(source.text(name)) {
                report(source, found, name);
            }
        }
    })
}

fn report(source: &Source<'_, '_>, found: &mut Found<'_>, name: Ref) {
    let text = source.text(name);
    found.node(
        source,
        name,
        format!("The name `{text}` breaks the pattern"),
    );
}

fn only(options: &mut Options<'_>, kinds: &[Kind]) {
    _ = options.tokens(kinds, &[]);
}

fn package(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::PackageDef]);
    let format = options.pattern("format", "^[a-z]+(\\.[a-zA-Z_]\\w*)*$");
    Box::new(move |source, found| {
        let Some(package) = source.child(source.tree.root(), Kind::PackageDef) else {
            return;
        };
        let name = source.full_name(package);
        if let Some(first) = name.first()
            && !format.finds(&source.join(&name))
        {
            found.node(source, *first, "The package name breaks the pattern");
        }
    })
}

const TYPES: [Kind; 5] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::RecordDef,
];

fn type_name(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(&TYPES, &[]);
    let allowed = Allowed::new(options);
    names(options, "^[A-Z][a-zA-Z0-9]*$", move |source, at| {
        kinds.has(source.kind(at)) && allowed.has_any(source, at)
    })
}

fn method(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::MethodDef]);
    let allowed = Allowed::new(options);
    let allows_class_name = options.flag("allowClassName", false);
    let format = options.pattern("format", CAMEL);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::MethodDef {
                continue;
            }
            let Some(name) = source.child(at, Kind::Ident) else {
                continue;
            };
            let text = source.text(name);
            if !format.finds(text) && allowed.has_any(source, at) && !is_overridden(source, at) {
                report(source, found, name);
            }
            if !allows_class_name && class_name(source, at) == Some(text) {
                found.node(
                    source,
                    name,
                    format!("The method `{text}` has the name of its class"),
                );
            }
        }
    })
}

fn class_name<'s>(source: &Source<'_, 's>, method: Ref) -> Option<&'s str> {
    let block = source.parent(method)?;
    let owner = source.child(source.parent(block)?, Kind::Ident)?;
    Some(source.text(owner))
}

fn is_static_final(source: &Source<'_, '_>, at: Ref) -> (bool, bool) {
    (
        source.has_modifier(at, Kind::LiteralStatic),
        source.has_modifier(at, Kind::Final),
    )
}

fn member(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::VariableDef]);
    let allowed = Allowed::new(options);
    names(options, CAMEL, move |source, at| {
        is_field(source, at)
            && !is_static_final(source, at).0
            && !is_implicit_constant(source, at)
            && allowed.has_any(source, at)
    })
}

fn static_variable(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::VariableDef]);
    let allowed = Allowed::new(options);
    names(options, CAMEL, move |source, at| {
        is_field(source, at)
            && is_static_final(source, at) == (true, false)
            && !is_implicit_constant(source, at)
            && allowed.has_any(source, at)
    })
}

fn constant(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::VariableDef]);
    let allowed = Allowed::new(options);
    names(
        options,
        "^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$",
        move |source, at| {
            is_field(source, at)
                && (is_static_final(source, at) == (true, true) || is_implicit_constant(source, at))
                && !matches!(
                    source.name(at),
                    "serialVersionUID" | "serialPersistentFields"
                )
                && !in_code(source, at)
                && allowed.has_any(source, at)
        },
    )
}

fn in_code(source: &Source<'_, '_>, at: Ref) -> bool {
    let mut above = source.tree.ancestors(at);
    above.any(|above| {
        matches!(
            source.kind(above),
            Kind::MethodDef
                | Kind::CtorDef
                | Kind::CompactCtorDef
                | Kind::InstanceInit
                | Kind::StaticInit
                | Kind::Lambda
        )
    })
}

fn parameter(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::ParameterDef]);
    let allowed = Allowed::from_list(options);
    let ignores_overridden = options.flag("ignoreOverridden", false);
    names(options, CAMEL, move |source, at| {
        let is_parameter = source.kind(at) == Kind::ParameterDef
            && source.parent_kind(at) == Some(Kind::Parameters);
        let method = source.parent(at).and_then(|list| source.parent(list));
        let Some(method) = method.filter(|_| is_parameter) else {
            return false;
        };
        matches!(source.kind(method), Kind::MethodDef | Kind::CtorDef)
            && allowed.has(method_access(source, method))
            && !(ignores_overridden && starts_with_override(source, method))
    })
}

fn starts_with_override(source: &Source<'_, '_>, method: Ref) -> bool {
    let modifiers = source.child(method, Kind::Modifiers);
    let first = modifiers.and_then(|modifiers| source.first(modifiers));
    first.is_some_and(|first| source.name(first) == "Override")
}

fn method_access(source: &Source<'_, '_>, method: Ref) -> Access {
    let access = access(source, method);
    let block = source.parent(method);
    let in_enum = block.and_then(|block| source.parent_kind(block)) == Some(Kind::EnumDef);
    if in_enum && source.kind(method) == Kind::CtorDef && access == Access::Package {
        Access::Private
    } else {
        access
    }
}

fn local_variable(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::VariableDef]);
    let allows_short = options.flag("allowOneCharVarInForLoop", false);
    names(options, CAMEL_OR_UNNAMED, move |source, at| {
        if source.kind(at) != Kind::VariableDef || is_field(source, at) {
            return false;
        }
        let in_for = matches!(
            source.parent_kind(at),
            Some(Kind::ForInit | Kind::ForEachClause)
        );
        if allows_short && in_for {
            source.name(at).encode_utf16().count() != 1
        } else {
            !is_static_final(source, at).1
        }
    })
}

fn local_final_variable(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[Kind::VariableDef, Kind::ParameterDef, Kind::Resource],
        &[],
    );
    names(options, CAMEL_OR_UNNAMED, move |source, at| {
        let kind = source.kind(at);
        kinds.has(kind)
            && match kind {
                Kind::Resource => source.has(at, Kind::Type),
                Kind::ParameterDef => {
                    source.parent_kind(at) == Some(Kind::LiteralCatch)
                        && is_static_final(source, at).1
                }
                _ => !is_field(source, at) && is_static_final(source, at).1,
            }
    })
}

fn catch_parameter(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::ParameterDef]);
    names(options, "^(e|t|ex|[a-z][a-z][a-zA-Z]+|_)$", |source, at| {
        source.kind(at) == Kind::ParameterDef && source.parent_kind(at) == Some(Kind::LiteralCatch)
    })
}

fn is_lambda_parameter(source: &Source<'_, '_>, at: Ref) -> bool {
    let list = source.parent(at);
    match source.kind(at) {
        Kind::Lambda => source.is(source.first(at), Kind::Ident),
        Kind::ParameterDef => list.and_then(|list| source.parent_kind(list)) == Some(Kind::Lambda),
        _ => false,
    }
}

fn lambda_parameter(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::Lambda]);
    names(options, CAMEL_OR_UNNAMED, is_lambda_parameter)
}

fn pattern_variable(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::PatternVariableDef]);
    names(options, CAMEL_OR_UNNAMED, |source, at| {
        source.kind(at) == Kind::PatternVariableDef
    })
}

fn record_component(options: &mut Options<'_>) -> Check {
    only(options, &[Kind::RecordComponentDef]);
    names(options, CAMEL, |source, at| {
        source.kind(at) == Kind::RecordComponentDef
    })
}

fn type_parameter(options: &mut Options<'_>, owner: Kind) -> Check {
    only(options, &[Kind::TypeParameter]);
    names(options, "^[A-Z]$", move |source, at| {
        let list = source.parent(at);
        source.kind(at) == Kind::TypeParameter
            && list.and_then(|list| source.parent_kind(list)) == Some(owner)
    })
}

fn illegal_identifier(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::ClassDef,
            Kind::InterfaceDef,
            Kind::EnumDef,
            Kind::AnnotationDef,
            Kind::AnnotationFieldDef,
            Kind::ParameterDef,
            Kind::VariableDef,
            Kind::MethodDef,
            Kind::EnumConstantDef,
            Kind::PatternVariableDef,
            Kind::RecordDef,
            Kind::RecordComponentDef,
            Kind::Lambda,
        ],
        &[],
    );
    names(
        options,
        "^(?!var$|\\S*\\$)\\S+$",
        move |source, at| match source.kind(at) {
            Kind::Lambda => kinds.has(Kind::Lambda) && is_lambda_parameter(source, at),
            kind => kinds.has(kind),
        },
    )
}
