use super::super::super::super::tree::{Kind, Ref};
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::Check;

const OWNERS: [Kind; 6] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::RecordDef,
    Kind::AnnotationDef,
    Kind::LiteralNew,
];

pub(super) fn redundant_modifier(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::MethodDef,
            Kind::VariableDef,
            Kind::AnnotationFieldDef,
            Kind::InterfaceDef,
            Kind::CtorDef,
            Kind::ClassDef,
            Kind::EnumDef,
            Kind::Resource,
            Kind::AnnotationDef,
            Kind::RecordDef,
            Kind::PatternVariableDef,
            Kind::LiteralCatch,
            Kind::Lambda,
        ],
        &[],
    );
    let version = options.java_version("jdkVersion", 22);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            if !kinds.has(kind) {
                continue;
            }
            let mut report = |declaration: Ref, redundant: &[Kind]| {
                let modifiers = source.child(declaration, Kind::Modifiers);
                for modifier in modifiers.into_iter().flat_map(|all| source.children(all)) {
                    if redundant.contains(&source.kind(modifier)) {
                        let name = source.text(modifier);
                        found.node(source, modifier, format!("Drop the modifier `{name}`"));
                    }
                }
            };
            if version >= 17 && (kind == Kind::MethodDef || OWNERS.contains(&kind)) {
                report(at, &[Kind::Strictfp]);
            }
            if version >= 22 {
                for variable in variables(source, at) {
                    if source.name(variable) == "_" {
                        report(variable, &[Kind::Final]);
                    }
                }
            }
            if kind == Kind::MethodDef && !source.has(at, Kind::Slist) {
                let parameters = source.child(at, Kind::Parameters);
                for parameter in parameters.into_iter().flat_map(|all| source.children(all)) {
                    if source.kind(parameter) == Kind::ParameterDef {
                        report(parameter, &[Kind::Final]);
                    }
                }
            }
            report(at, redundant(source, at));
        }
    })
}

fn variables(source: &Source<'_, '_>, at: Ref) -> Vec<Ref> {
    let list = match source.kind(at) {
        Kind::VariableDef | Kind::PatternVariableDef => return vec![at],
        Kind::LiteralCatch => Some(at),
        Kind::Lambda => source.child(at, Kind::Parameters),
        _ => None,
    };
    list.into_iter()
        .flat_map(|list| source.children(list))
        .filter(|child| source.kind(*child) == Kind::ParameterDef)
        .collect()
}

fn redundant(source: &Source<'_, '_>, at: Ref) -> &'static [Kind] {
    let body = source
        .parent(at)
        .filter(|body| source.kind(*body) == Kind::Objblock);
    let owner = body.and_then(|body| source.parent(body));
    let in_interface =
        source.is(owner, Kind::InterfaceDef) || source.is(owner, Kind::AnnotationDef);
    match source.kind(at) {
        Kind::InterfaceDef | Kind::AnnotationDef if in_interface => {
            &[Kind::LiteralPublic, Kind::Abstract, Kind::LiteralStatic]
        }
        Kind::InterfaceDef | Kind::AnnotationDef => &[Kind::Abstract, Kind::LiteralStatic],
        Kind::EnumDef | Kind::ClassDef if in_interface => {
            &[Kind::LiteralPublic, Kind::LiteralStatic]
        }
        Kind::EnumDef => &[Kind::LiteralStatic],
        Kind::RecordDef if in_interface => &[Kind::LiteralPublic, Kind::Final, Kind::LiteralStatic],
        Kind::RecordDef => &[Kind::Final, Kind::LiteralStatic],
        Kind::Resource => &[Kind::Final],
        Kind::AnnotationFieldDef | Kind::VariableDef if in_interface => &[
            Kind::LiteralPublic,
            Kind::Abstract,
            Kind::LiteralStatic,
            Kind::Final,
        ],
        Kind::MethodDef if in_interface => &[Kind::LiteralPublic, Kind::Abstract, Kind::Final],
        Kind::MethodDef => method(source, at, owner),
        Kind::CtorDef => constructor(source, owner),
        _ => &[],
    }
}

fn method(source: &Source<'_, '_>, method: Ref, owner: Option<Ref>) -> &'static [Kind] {
    let is_private = source.has_modifier(method, Kind::LiteralPrivate);
    if owner.is_none() && !is_private {
        return if overrides_object(source, method) {
            &[]
        } else {
            &[Kind::LiteralPublic]
        };
    }
    let cannot_be_overridden = owner.is_some_and(|owner| match source.kind(owner) {
        Kind::ClassDef => source.has_modifier(owner, Kind::Final),
        Kind::EnumDef => source.has_modifier(method, Kind::LiteralStatic),
        Kind::LiteralNew | Kind::EnumConstantDef => true,
        Kind::RecordDef => is_in_closed_type(source, owner),
        _ => false,
    });
    let is_final = cannot_be_overridden || is_private;
    if is_final && !source.is_annotated(method, &["SafeVarargs".to_owned()]) {
        &[Kind::Final]
    } else {
        &[]
    }
}

fn is_in_closed_type(source: &Source<'_, '_>, record: Ref) -> bool {
    let types = [
        Kind::ClassDef,
        Kind::EnumDef,
        Kind::LiteralNew,
        Kind::EnumConstantDef,
    ];
    source
        .above(record, &types)
        .is_some_and(|outer| match source.kind(outer) {
            Kind::ClassDef => source.has_modifier(outer, Kind::Final),
            kind => kind != Kind::EnumDef,
        })
}

fn overrides_object(source: &Source<'_, '_>, method: Ref) -> bool {
    let parameters = source.child(method, Kind::Parameters);
    let mut parameters = parameters
        .into_iter()
        .flat_map(|all| source.children(all))
        .filter(|at| source.kind(*at) == Kind::ParameterDef);
    let first = parameters.next();
    match source.name(method) {
        "hashCode" | "toString" | "clone" | "finalize" => first.is_none(),
        "equals" => {
            let ty = first.and_then(|first| source.child(first, Kind::Type));
            let is_array = ty.is_some_and(|ty| source.has(ty, Kind::ArrayDeclarator));
            let name = ty.filter(|_| !is_array).and_then(|ty| source.first(ty));
            let name = name.map(|name| source.dotted(name));
            matches!(name.as_deref(), Some("Object" | "java.lang.Object"))
                && parameters.next().is_none()
        }
        _ => false,
    }
}

fn constructor(source: &Source<'_, '_>, owner: Option<Ref>) -> &'static [Kind] {
    let Some(owner) = owner else {
        return &[];
    };
    if source.kind(owner) == Kind::EnumDef {
        return &[Kind::LiteralPrivate];
    }
    let mut owners = std::iter::once(owner).chain(source.tree.ancestors(owner));
    let is_public = owners.all(|at| !OWNERS.contains(&source.kind(at)) || is_public(source, at));
    if is_public || source.has_modifier(owner, Kind::LiteralProtected) {
        &[]
    } else {
        &[Kind::LiteralPublic]
    }
}

fn is_public(source: &Source<'_, '_>, declaration: Ref) -> bool {
    let owner = source.above(declaration, &OWNERS);
    source.has_modifier(declaration, Kind::LiteralPublic) || source.is(owner, Kind::InterfaceDef)
}
