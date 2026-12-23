use super::super::super::options::Options;
use super::super::super::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Access {
    Public,
    Protected,
    Package,
    Private,
}

impl Access {
    pub(in super::super) fn pick<T>(self, [public, protected, package, private]: [T; 4]) -> T {
        match self {
            Self::Public => public,
            Self::Protected => protected,
            Self::Package => package,
            Self::Private => private,
        }
    }
}

pub(in super::super) struct Allowed([bool; 4]);

impl Allowed {
    pub(super) fn new(options: &mut Options<'_>) -> Self {
        Self([
            options.flag("applyToPublic", true),
            options.flag("applyToProtected", true),
            options.flag("applyToPackage", true),
            options.flag("applyToPrivate", true),
        ])
    }

    pub(in super::super) fn from_list(options: &mut Options<'_>) -> Self {
        let name = "accessModifiers";
        let mut allowed = [false; 4];
        for word in options.words(name, "public, protected, package, private") {
            match word.to_ascii_lowercase().as_str() {
                "public" => allowed[0] = true,
                "protected" => allowed[1] = true,
                "package" => allowed[2] = true,
                "private" => allowed[3] = true,
                _ => options.refuse(name),
            }
        }
        Self(allowed)
    }

    pub(in super::super) fn has(&self, access: Access) -> bool {
        access.pick(self.0)
    }

    pub(super) fn has_any(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        self.has(access(source, at)) || (self.has(Access::Public) && is_always_public(source, at))
    }
}

const TYPES: [Kind; 6] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::RecordDef,
    Kind::AnnotationDef,
    Kind::LiteralNew,
];

fn owner(source: &Source<'_, '_>, at: Ref) -> Option<Kind> {
    std::iter::once(at)
        .chain(source.tree.ancestors(at))
        .map(|above| source.kind(above))
        .find(|kind| TYPES.contains(kind))
}

pub(in super::super) fn access(source: &Source<'_, '_>, at: Ref) -> Access {
    if source.has_modifier(at, Kind::LiteralPublic) {
        Access::Public
    } else if source.has_modifier(at, Kind::LiteralProtected) {
        Access::Protected
    } else if source.has_modifier(at, Kind::LiteralPrivate) {
        Access::Private
    } else if in_interface(source, at) {
        Access::Public
    } else {
        Access::Package
    }
}

fn is_always_public(source: &Source<'_, '_>, at: Ref) -> bool {
    match owner(source, at) {
        Some(Kind::AnnotationDef) => true,
        Some(Kind::InterfaceDef) => !source.has_modifier(at, Kind::LiteralPrivate),
        _ => false,
    }
}

pub(super) fn is_field(source: &Source<'_, '_>, at: Ref) -> bool {
    source.kind(at) == Kind::VariableDef
        && matches!(
            source.parent_kind(at),
            Some(Kind::Objblock | Kind::CompactCompilationUnit)
        )
}

pub(in super::super) fn in_interface(source: &Source<'_, '_>, at: Ref) -> bool {
    matches!(
        owner(source, at),
        Some(Kind::InterfaceDef | Kind::AnnotationDef)
    )
}

pub(in super::super) fn has_annotation(
    source: &Source<'_, '_>,
    declaration: Ref,
    name: &str,
) -> bool {
    source.annotations(declaration).any(|annotation| {
        let written = source.join(&source.full_name(annotation));
        written == name
    })
}

pub(in super::super) fn is_overridden(source: &Source<'_, '_>, method: Ref) -> bool {
    ["Override", "java.lang.Override"]
        .iter()
        .any(|name| has_annotation(source, method, name))
}
