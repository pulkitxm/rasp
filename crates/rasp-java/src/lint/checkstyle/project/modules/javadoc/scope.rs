use super::super::super::super::tree::{Kind, Ref};
use super::super::super::options::Options;
use super::super::super::source::Source;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scope {
    Nothing,
    Public,
    Protected,
    Package,
    Private,
    Anonymous,
}

const SCOPES: [(&str, Scope); 6] = [
    ("nothing", Scope::Nothing),
    ("public", Scope::Public),
    ("protected", Scope::Protected),
    ("package", Scope::Package),
    ("private", Scope::Private),
    ("anoninner", Scope::Anonymous),
];

pub(super) struct Scopes {
    wanted: Scope,
    excluded: Option<Scope>,
}

pub(super) struct Access(Vec<Scope>);

pub(super) const fn is_type(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::ClassDef | Kind::InterfaceDef | Kind::EnumDef | Kind::RecordDef | Kind::AnnotationDef
    )
}

fn enclosing(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    let mut above = source.tree.ancestors(at);
    above.find(|above| is_type(source.kind(*above)) || is_anonymous(source, *above))
}

fn is_anonymous(source: &Source<'_, '_>, at: Ref) -> bool {
    source.kind(at) == Kind::LiteralNew
}

pub(super) fn is_in_open_type(source: &Source<'_, '_>, at: Ref) -> bool {
    enclosing(source, at)
        .is_some_and(|outer| matches!(source.kind(outer), Kind::InterfaceDef | Kind::AnnotationDef))
}

pub(super) fn declared(source: &Source<'_, '_>, at: Ref) -> Scope {
    if source.has_modifier(at, Kind::LiteralPublic) {
        Scope::Public
    } else if source.has_modifier(at, Kind::LiteralProtected) {
        Scope::Protected
    } else if source.has_modifier(at, Kind::LiteralPrivate) {
        Scope::Private
    } else if is_in_open_type(source, at) || source.kind(at) == Kind::EnumConstantDef {
        Scope::Public
    } else if source.kind(at) == Kind::CtorDef && is_in_enum(source, at) {
        Scope::Private
    } else {
        Scope::Package
    }
}

fn is_in_enum(source: &Source<'_, '_>, at: Ref) -> bool {
    let mut above = source.tree.ancestors(at);
    let owner = above.find(|above| {
        let kind = source.kind(*above);
        is_anonymous(source, *above) || is_type(kind) && kind != Kind::RecordDef
    });
    source.is(owner, Kind::EnumDef)
}

pub(super) fn surrounding(source: &Source<'_, '_>, at: Ref) -> Option<Scope> {
    let above = source.tree.ancestors(at);
    let scopes = above.filter_map(|above| {
        if is_anonymous(source, above) {
            Some(Scope::Anonymous)
        } else if is_type(source.kind(above)) {
            Some(declared(source, above))
        } else {
            None
        }
    });
    scopes.max()
}

impl Scopes {
    pub(super) fn new(options: &mut Options<'_>, wanted: Scope) -> Self {
        let excluded = options.given("excludeScope").is_some();
        Self {
            wanted: options.choice("scope", wanted, &SCOPES),
            excluded: excluded.then(|| options.choice("excludeScope", wanted, &SCOPES)),
        }
    }

    fn reach(source: &Source<'_, '_>, at: Ref) -> Scope {
        declared(source, at).max(surrounding(source, at).unwrap_or(Scope::Nothing))
    }

    pub(super) fn has(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        let reach = Self::reach(source, at);
        reach <= self.wanted && self.excluded.is_none_or(|excluded| reach > excluded)
    }

    pub(super) fn has_method(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        let is_excluded = |scope: Scope| self.excluded == Some(scope);
        Self::reach(source, at) <= self.wanted
            && !is_excluded(declared(source, at))
            && !surrounding(source, at).is_some_and(is_excluded)
    }
}

impl Access {
    pub(super) fn new(options: &mut Options<'_>) -> Self {
        let words = options.words("accessModifiers", "public,protected,package,private");
        let mut scopes = Vec::new();
        for word in words {
            let known = SCOPES[1..5].iter();
            match known
                .clone()
                .find(|(name, _)| name.eq_ignore_ascii_case(&word))
            {
                Some((_, scope)) => scopes.push(*scope),
                None => options.refuse("accessModifiers"),
            }
        }
        Self(scopes)
    }

    pub(super) fn has(&self, scope: Scope) -> bool {
        self.0.contains(&scope)
    }
}
