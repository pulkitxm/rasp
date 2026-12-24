use std::collections::BTreeSet;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) fn array_type_style(options: &mut Options<'_>) -> Check {
    let is_java = options.flag("javaStyle", true);
    Box::new(move |source, found| {
        for at in source.all(Kind::ArrayDeclarator) {
            let Some(ty) = source.parent(at) else {
                continue;
            };
            let owner = source.parent(ty);
            if source.is(owner, Kind::LiteralInstanceof) {
                continue;
            }
            let name = owner.and_then(|owner| source.child(owner, Kind::Ident));
            let follows = source.kind(ty) == Kind::Type
                && name.is_some_and(|name| is_after(source, name, at));
            let is_wrong = if is_java || source.is(owner, Kind::MethodDef) {
                follows
            } else {
                matches!(source.kind(ty), Kind::Type | Kind::TypeArgument) && !follows
            };
            if is_wrong {
                let message = if is_java || source.is(owner, Kind::MethodDef) {
                    "Put the brackets after the type"
                } else {
                    "Put the brackets after the name"
                };
                found.node(source, at, message);
            }
        }
    })
}

fn is_after(source: &Source<'_, '_>, name: Ref, bracket: Ref) -> bool {
    let column = |at| source.raw_column(source.start(at));
    source.line(name) <= source.line(bracket) && column(name) < column(bracket)
}

struct Imports {
    package: Option<String>,
    names: Vec<String>,
    stars: Vec<String>,
    declared: BTreeSet<String>,
}

impl Imports {
    fn new(source: &Source<'_, '_>) -> Self {
        let mut all = Self {
            package: None,
            names: Vec::new(),
            stars: Vec::new(),
            declared: BTreeSet::new(),
        };
        for at in source.tree.walk() {
            match source.kind(at) {
                Kind::PackageDef => {
                    let name = source.child(at, Kind::Dot);
                    let name = name.or_else(|| source.child(at, Kind::Ident));
                    all.package = name.map(|name| source.dotted(name));
                }
                Kind::Import => all.import(source, at),
                Kind::ClassDef | Kind::RecordDef => {
                    _ = all.declared.insert(source.name(at).to_owned());
                }
                _ => {}
            }
        }
        all
    }

    fn import(&mut self, source: &Source<'_, '_>, at: Ref) {
        let Some(name) = source.first(at) else {
            return;
        };
        if source.has(name, Kind::Star) {
            self.stars
                .extend(source.first(name).map(|name| source.dotted(name)));
        } else {
            self.names.push(source.dotted(name));
        }
    }

    fn finds(&self, name: &str, class: &str) -> bool {
        let inside = |package: &str| {
            class
                .strip_prefix(package)
                .and_then(|rest| rest.strip_prefix('.'))
                == Some(name)
        };
        let is_imported =
            |import: &String| import == class && import.rsplit('.').next() == Some(name);
        name == class
            || (inside("java.lang") && !self.declared.contains(name))
            || self.package.as_deref().is_some_and(inside)
            || self.names.iter().any(is_imported)
            || (!name.contains('.') && self.stars.iter().any(|package| inside(package)))
    }
}

pub(super) fn illegal_instantiation(options: &mut Options<'_>) -> Check {
    let classes = options.words("classes", "");
    Box::new(move |source, found| {
        if classes.is_empty() {
            return;
        }
        let imports = Imports::new(source);
        for at in source.all(Kind::LiteralNew) {
            if source.has(at, Kind::ArrayDeclarator) {
                continue;
            }
            let Some(name) = source.first(at).map(|name| source.dotted(name)) else {
                continue;
            };
            if classes.iter().any(|class| imports.finds(&name, class)) {
                found.node(source, at, format!("Do not create `{name}` with `new`"));
            }
        }
    })
}

pub(super) fn multiple_variables(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.all(Kind::VariableDef) {
            let Some(next) = source.next(at) else {
                continue;
            };
            let after = match source.kind(next) {
                Kind::Comma if source.parent_kind(at) != Some(Kind::ForInit) => {
                    let message = "Declare each variable in its own statement";
                    found.token(source.leftmost(at), message);
                    continue;
                }
                Kind::Semi => source.next(next),
                _ => Some(next),
            };
            let Some(after) = after.filter(|after| source.kind(*after) == Kind::VariableDef) else {
                continue;
            };
            let last = source.line(source.deepest(at));
            if last == source.file.line(source.leftmost(after)) {
                let message = "Declare each variable on its own line";
                found.token(source.leftmost(at), message);
            }
        }
    })
}
