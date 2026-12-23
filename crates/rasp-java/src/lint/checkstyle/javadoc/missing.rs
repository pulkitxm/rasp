use super::Docs;
use crate::arena::Arena;
use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};
use crate::lint::{File, Finding};

pub(super) fn class<'f>(file: &'f File<'_>, id: Id) -> Option<&'f Class<'f>> {
    match file.data(id) {
        Data::Class(class) => Some(class),
        _ => None,
    }
}

const fn is_open_type(kind: ClassKind) -> bool {
    matches!(kind, ClassKind::Interface | ClassKind::Annotation)
}

fn enclosing(file: &File<'_>, id: Id) -> Option<Id> {
    file.ancestors(id)
        .find(|outer| class(file, *outer).is_some())
}

pub(super) fn is_visible(file: &File<'_>, id: Id, modifiers: Id) -> bool {
    let Data::Modifiers { flags, .. } = file.data(modifiers) else {
        return false;
    };
    let implied = !flags.contains(Flags::PRIVATE)
        && enclosing(file, id)
            .and_then(|outer| class(file, outer))
            .is_some_and(|outer| is_open_type(outer.kind));
    flags.contains(Flags::PUBLIC) || flags.contains(Flags::PROTECTED) || implied
}

fn has_annotation(file: &File<'_>, modifiers: Id, names: &[&str]) -> bool {
    let Data::Modifiers { annotations, .. } = file.data(modifiers) else {
        return false;
    };
    annotations.iter().any(|annotation| {
        matches!(file.data(*annotation), Data::Annotation { ty, .. }
            if names.contains(&file.text(file.ast[*ty].start, file.ast[*ty].end)))
    })
}

pub(super) fn constant_owner(file: &File<'_>, body: Id) -> Option<Id> {
    let creation = file.parent(body)?;
    let constant = file.parent(creation)?;
    let is_body = matches!(file.data(constant), Data::Variable(variable) if variable.enum_constant);
    file.parent(constant)
        .filter(|owner| is_body && class(file, *owner).is_some())
}

struct Reach {
    types: Arena<bool>,
    methods: Arena<bool>,
}

fn reach(file: &File<'_>) -> Reach {
    let mut reach = Reach {
        types: vec![false; file.ast.len()].into(),
        methods: vec![false; file.ast.len()].into(),
    };
    for (id, node) in file.nodes() {
        let index = id.0 as usize;
        let Data::Class(class) = &node.data else {
            continue;
        };
        let owner = if class.name.is_empty() {
            constant_owner(file, id)
        } else {
            enclosing(file, id)
        };
        let outer = |all: &Arena<bool>| owner.is_none_or(|owner| all[owner]);
        if class.kind == ClassKind::Implicit || class.name.is_empty() && owner.is_none() {
            continue;
        }
        let public = matches!(file.data(class.modifiers),
            Data::Modifiers { flags, .. } if flags.contains(Flags::PUBLIC));
        let body = class.name.is_empty();
        let visible = body || is_visible(file, id, class.modifiers);
        let listed = body || public || class.kind == ClassKind::Annotation;
        reach.types[index] = visible && outer(&reach.types);
        reach.methods[index] = visible && listed && outer(&reach.methods);
    }
    reach
}

pub(super) fn is_plain(file: &File<'_>, modifiers: Id) -> bool {
    matches!(file.data(modifiers), Data::Modifiers { flags, annotations }
        if flags.0 == 0 && annotations.is_empty())
}

pub(super) fn qualifier(file: &File<'_>, mut ty: Id) -> Option<u32> {
    loop {
        match file.data(ty) {
            Data::ArrayType { element } => ty = *element,
            Data::ParameterizedType { ty: base, .. } | Data::AnnotatedType { ty: base, .. } => {
                ty = *base;
            }
            Data::MemberSelect { expr, .. } => {
                return file.next(file.ast[*expr].end).map(|dot| dot.start);
            }
            _ => return None,
        }
    }
}

pub(super) fn check(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    let reach = reach(file);
    let is_member_of = |id: Id, all: &Arena<bool>| {
        file.parent(id)
            .and_then(|parent| all.find(parent.0 as usize))
            .copied()
            .unwrap_or_default()
    };
    for (id, node) in file.nodes() {
        if docs.has(node.start) {
            continue;
        }
        match &node.data {
            Data::Class(class)
                if reach.types[id]
                    && !class.name.is_empty()
                    && !docs.has_declaration(file.line(node.start))
                    && !has_annotation(file, class.modifiers, &["Generated"]) =>
            {
                let message = format!("Document `{}` with a Javadoc comment", class.name);
                found.push(file.finding("MissingJavadocType", node.start, message));
            }
            Data::Method(method)
                if is_member_of(id, &reach.methods)
                    && is_visible(file, id, method.modifiers)
                    && !has_annotation(file, method.modifiers, &["Override", "Test"])
                    && !is_accessor(file, method) =>
            {
                let message = format!("Document `{}` with a Javadoc comment", method.name);
                let is_bare = is_plain(file, method.modifiers) && method.type_params.is_empty();
                let start = method
                    .return_type
                    .filter(|_| is_bare)
                    .and_then(|ty| qualifier(file, ty))
                    .unwrap_or(node.start);
                found.push(file.finding("MissingJavadocMethod", start, message));
            }
            _ => {}
        }
    }
}

fn is_property(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
}

fn is_accessor(file: &File<'_>, method: &Method<'_>) -> bool {
    let getter = is_property(method.name, "get") || is_property(method.name, "is");
    let setter = is_property(method.name, "set");
    if !method.type_params.is_empty()
        || !method.throws.is_empty()
        || method.receiver.is_some()
        || method.constructor
        || !(getter && method.params.is_empty() || setter && method.params.len() == 1)
    {
        return false;
    }
    let Some(Data::Block { statements, .. }) = method.body.map(|body| file.data(body)) else {
        return false;
    };
    let [statement] = statements[..] else {
        return false;
    };
    match file.data(statement) {
        Data::Return { .. } => getter,
        Data::ExpressionStatement { expr } => {
            setter && matches!(file.data(*expr), Data::Assignment { .. })
        }
        _ => false,
    }
}
