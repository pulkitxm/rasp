use super::super::project::Check;
use super::super::report::{Kind, report};
use super::super::tree;
use super::super::types::{ClassId, FieldId, NameKind, Scope, Variable, access};
use super::super::{File, Violation};
use super::imports::{dotted, is_in_module};
use crate::ast::{Data, Flags, Id};
use crate::lint::checkstyle::project::Options;

const RULE: Kind = ("UnnecessaryFullyQualifiedName", 4);

struct Segment<'s> {
    name: Id,
    whole: Id,
    class: ClassId,
    simple: &'s str,
    is_plain: bool,
}

#[derive(Clone, Copy)]
struct Members {
    methods: bool,
    fields: bool,
}

const ALL: Members = Members {
    methods: true,
    fields: true,
};

pub(super) fn unnecessary(file: &File<'_>, found: &mut Vec<Violation>) {
    removable(file, ALL, found);
}

pub(crate) fn unnecessary_qualifiers(options: &mut Options<'_>) -> Check {
    let members = Members {
        methods: options.flag("reportStaticMethods", true),
        fields: options.flag("reportStaticFields", true),
    };
    Box::new(move |file, found| removable(file, members, found))
}

#[expect(
    clippy::similar_names,
    reason = "the names follow the terms of the grammar"
)]
fn removable(file: &File<'_>, members: Members, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, node) in file.nodes() {
        let is_package_qualified = match node.data {
            Data::Identifier { .. } => false,
            Data::MemberSelect { .. } => true,
            _ => continue,
        };
        let Some((class, qualified)) = class_of(file, id) else {
            continue;
        };
        if qualified != is_package_qualified {
            continue;
        }
        let Some(mut next) = segment(file, id, class) else {
            continue;
        };
        let mut qualifier = if qualified {
            types.class(class).package
        } else {
            String::new()
        };
        let mut reason = qualified.then(|| type_scope(file, &next)).flatten();
        while reason.is_some()
            && next.is_plain
            && let Some(outer) = outer_segment(file, next.whole)
            && let Some(wider) = type_scope(file, &outer)
        {
            qualifier.push('.');
            qualifier.push_str(next.simple);
            reason = Some(wider);
            next = outer;
        }
        let member = member_in_scope(file, &next, members);
        let (name, reason) = match (member, reason) {
            (Some((name, reason)), _) => {
                if !qualifier.is_empty() {
                    qualifier.push('.');
                }
                qualifier.push_str(next.simple);
                (name, reason)
            }
            (None, Some(reason)) => (next.simple.to_owned(), Some(reason)),
            (None, None) => continue,
        };
        let reason = reason.map_or("", describe);
        let message =
            format!("Unnecessary qualifier '{qualifier}': '{name}' is already in scope{reason}");
        report(file, found, RULE, tree::span(file, next.whole), message);
    }
}

const fn describe(scope: Scope) -> &'static str {
    match scope {
        Scope::JavaLang => " because it is declared in java.lang",
        Scope::SamePackage | Scope::SameFile => " because it is declared in the same package",
        Scope::Single | Scope::OnDemand => " because it is imported in this file",
        Scope::Inherited => " because it is inherited by an enclosing type",
        Scope::Member | Scope::Enclosing | Scope::TypeParameter | Scope::Local => {
            " because it is declared in an enclosing type"
        }
    }
}

fn class_of(file: &File<'_>, id: Id) -> Option<(ClassId, bool)> {
    let types = file.types();
    if types.name_kind(id) == NameKind::Type {
        return types.named_class(id);
    }
    if !is_in_module(file, id) {
        return None;
    }
    let class = types.find_class(&dotted(file, id))?;
    let Data::MemberSelect { expr, .. } = *file.data(id) else {
        return Some((class, false));
    };
    Some((class, types.find_class(&dotted(file, expr)).is_none()))
}

fn segment<'s>(file: &File<'s>, name: Id, class: ClassId) -> Option<Segment<'s>> {
    let mut whole = name;
    let mut is_plain = true;
    while let Some(above) = file.parent(whole) {
        match file.data(above) {
            Data::ParameterizedType { ty, .. } | Data::AnnotatedType { ty, .. } if *ty == whole => {
                whole = above;
                is_plain = false;
            }
            _ => break,
        }
    }
    Some(Segment {
        name,
        whole,
        class,
        simple: tree::simple_name(file, name)?,
        is_plain,
    })
}

fn outer_segment<'s>(file: &File<'s>, whole: Id) -> Option<Segment<'s>> {
    let above = file.parent(whole)?;
    if !matches!(file.data(above), Data::MemberSelect { .. }) {
        return None;
    }
    let (class, _) = class_of(file, above)?;
    segment(file, above, class)
}

fn type_scope<'s>(file: &File<'s>, segment: &Segment<'s>) -> Option<Scope> {
    let types = file.types();
    if types.class(segment.class).is_unresolved
        || types.is_variable_in_scope(segment.name, segment.simple)
        || is_declared_beside(file, segment.name, segment.simple)
    {
        return None;
    }
    let (scope, found) = types.type_scope(segment.name, segment.simple)?;
    let [only] = found.as_slice() else {
        return None;
    };
    (types.class_of(*only) == Some(segment.class)).then_some(scope)
}

fn is_declared_beside(file: &File<'_>, id: Id, name: &str) -> bool {
    let mut child = id;
    for above in file.ancestors(id) {
        match file.data(above) {
            Data::Variable(variable) => {
                if variable.init == Some(child) {
                    return false;
                }
                let Some(parent) = file.parent(above) else {
                    return false;
                };
                let siblings = match file.data(parent) {
                    Data::Block { statements, .. } | Data::Case { statements, .. } => statements,
                    Data::Try { .. } => return variable.name == name,
                    _ => return false,
                };
                let start = tree::span(file, above).0;
                let from = siblings.partition_point(|other| tree::span(file, *other).0 < start);
                return siblings
                    .iter()
                    .skip(from)
                    .filter_map(|other| tree::variable(file, *other))
                    .take_while(|other| other.modifiers == variable.modifiers)
                    .any(|other| other.name == name);
            }
            Data::Block { .. } | Data::Class(_) | Data::Method(_) | Data::Lambda { .. } => {
                return false;
            }
            _ => child = above,
        }
    }
    false
}

fn member_in_scope(
    file: &File<'_>,
    segment: &Segment<'_>,
    members: Members,
) -> Option<(String, Option<Scope>)> {
    let access = file.parent(segment.whole)?;
    let Data::MemberSelect { name, .. } = *file.data(access) else {
        return None;
    };
    let types = file.types();
    let call = file.parent(access).filter(|call| {
        matches!(file.data(*call), Data::MethodInvocation { select, .. } if *select == access)
    });
    if let Some(call) = call {
        let has_type_args = matches!(
            file.data(call),
            Data::MethodInvocation { type_args, .. } if !type_args.is_empty()
        );
        if has_type_args || !members.methods {
            return None;
        }
        let near = types.methods_in_scope(call, name);
        let invocation = types.call(call);
        if near.is_empty() || invocation.is_failed {
            return None;
        }
        let owner = types.method(invocation.sig.sym).owner;
        let is_same = near
            .iter()
            .all(|method| types.method(method.sym).owner == owner);
        return is_same.then(|| (shown(file, segment, owner, name), None));
    }
    if !members.fields
        || matches!(name, "this" | "super" | "class")
        || types.name_kind(access) == NameKind::Type
    {
        return None;
    }
    let Some(Variable::Field { field, .. }) = types.reference(access) else {
        return None;
    };
    let (scope, found) = types.variable_scope(access, name)?;
    let [Variable::Field { field: near, .. }] = found.as_slice() else {
        return None;
    };
    if *near != field
        || is_declared_beside(file, segment.name, name)
        || is_forward_reference(file, access, field)
    {
        return None;
    }
    let owner = types.field(field).owner;
    Some((shown(file, segment, owner, name), Some(scope)))
}

fn shown(file: &File<'_>, segment: &Segment<'_>, owner: ClassId, name: &str) -> String {
    if owner == segment.class {
        return name.to_owned();
    }
    format!("{}::{name}", file.types().class(owner).simple)
}

fn is_forward_reference(file: &File<'_>, access: Id, field: FieldId) -> bool {
    let field = file.types().field(field);
    let Some(declared) = field.declaration else {
        return false;
    };
    if field.flags & access::STATIC == 0 {
        return false;
    }
    let Some(member) = body_declaration(file, access) else {
        return false;
    };
    let is_static = match file.data(member) {
        Data::Variable(variable) => {
            variable.enum_constant || tree::effective(file, member).contains(Flags::STATIC)
        }
        Data::Block { is_static, .. } => *is_static,
        _ => false,
    };
    if !is_static || file.parent(member) != file.parent(declared) {
        return false;
    }
    let modifiers = |id| tree::variable(file, id).map(|variable| variable.modifiers);
    tree::span(file, member).0 <= tree::span(file, declared).0
        || modifiers(member) == modifiers(declared)
}

fn body_declaration(file: &File<'_>, id: Id) -> Option<Id> {
    file.ancestors(id).find(|above| {
        let is_member =
            || tree::parent_data(file, *above).is_some_and(|data| matches!(data, Data::Class(_)));
        match file.data(*above) {
            Data::Class(_) | Data::Method(_) => true,
            Data::Variable(_) | Data::Block { .. } => is_member(),
            _ => false,
        }
    })
}
