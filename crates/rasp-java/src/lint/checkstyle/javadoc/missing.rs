use super::Docs;
use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};
use crate::lint::{File, Finding};

pub(super) fn class<'f>(file: &'f File<'_>, id: Id) -> Option<&'f Class<'f>> {
    match file.data(id) {
        Data::Class(class) => Some(class),
        _ => None,
    }
}

fn is_open_type(kind: ClassKind) -> bool {
    matches!(kind, ClassKind::Interface | ClassKind::Annotation)
}

pub(super) fn is_visible(file: &File<'_>, id: Id, modifiers: Id) -> bool {
    let Data::Modifiers { flags, .. } = file.data(modifiers) else {
        return false;
    };
    let implied = !flags.contains(Flags::PRIVATE)
        && file
            .parent(id)
            .and_then(|parent| class(file, parent))
            .is_some_and(|parent| is_open_type(parent.kind));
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

struct Reach {
    types: Vec<bool>,
    methods: Vec<bool>,
}

fn reach(file: &File<'_>) -> Reach {
    let mut reach = Reach {
        types: vec![false; file.ast.len()],
        methods: vec![false; file.ast.len()],
    };
    for (id, node) in file.nodes() {
        let index = id.0 as usize;
        let parent = file.parent(id).map(|parent| parent.0 as usize);
        let outer = |all: &[bool]| parent.and_then(|parent| all.get(parent)).copied();
        let (types, methods) = match &node.data {
            Data::CompilationUnit { .. } => (true, true),
            Data::Class(class) if class.kind == ClassKind::Implicit => (true, true),
            Data::Class(class) if !class.name.is_empty() => {
                let visible = is_visible(file, id, class.modifiers);
                let public = matches!(file.data(class.modifiers),
                    Data::Modifiers { flags, .. } if flags.contains(Flags::PUBLIC));
                let listed = public || class.kind == ClassKind::Annotation;
                (
                    visible && outer(&reach.types) == Some(true),
                    visible && listed && outer(&reach.methods) == Some(true),
                )
            }
            _ => continue,
        };
        reach.types[index] = types;
        reach.methods[index] = methods;
    }
    reach
}

pub(super) fn check(file: &File<'_>, docs: &Docs, found: &mut Vec<Finding>) {
    let reach = reach(file);
    let is_member_of = |id: Id, all: &[bool]| {
        file.parent(id)
            .and_then(|parent| all.get(parent.0 as usize))
            .copied()
            .unwrap_or_default()
    };
    for (id, node) in file.nodes() {
        if docs.has(node.start) {
            continue;
        }
        match &node.data {
            Data::Class(class)
                if reach.types[id.0 as usize]
                    && class.kind != ClassKind::Implicit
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
                found.push(file.finding("MissingJavadocMethod", node.start, message));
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
