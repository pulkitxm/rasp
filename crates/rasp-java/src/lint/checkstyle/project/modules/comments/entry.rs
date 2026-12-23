use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

#[derive(Default)]
struct Owner {
    name: Option<String>,
    depth: isize,
}

impl Owner {
    fn enter(&mut self, name: impl FnOnce() -> String) {
        if self.depth == 0 {
            self.name = Some(name());
            self.depth = 1;
        }
    }

    fn leave(&mut self) {
        self.name = None;
        self.depth -= 1;
    }
}

pub(super) fn main_method(options: &mut Options<'_>) -> Check {
    let excluded = options.pattern("excludedClasses", "^$");
    Box::new(move |source, found| {
        let package = source.all(Kind::PackageDef).next();
        let package = package.and_then(|at| {
            let name = |child: &Ref| matches!(source.kind(*child), Kind::Dot | Kind::Ident);
            source.children(at).find(name)
        });
        let package = package.map(|name| source.dotted(name));
        let package = package.unwrap_or_default();
        let mut open = Vec::new();
        let mut owner = Owner::default();
        for at in source.tree.walk() {
            while open.pop_if(|end| *end <= source.start(at)).is_some() {
                owner.leave();
            }
            let kind = source.kind(at);
            if matches!(kind, Kind::ClassDef | Kind::RecordDef) {
                owner.enter(|| format!("{package}.{}", source.name(at)));
            }
            if kind == Kind::ClassDef {
                open.push(source.end(source.deep_last(at)));
            }
            if kind == Kind::MethodDef
                && let Some(name) = &owner.name
                && is_main(source, at)
                && !excluded.finds(name)
            {
                found.node(source, at, "Remove this `main` method");
            }
        }
    })
}

fn is_main(source: &Source<'_, '_>, method: Ref) -> bool {
    let is_void = source
        .child(method, Kind::Type)
        .is_some_and(|result| source.is(source.first(result), Kind::LiteralVoid));
    source.name(method) == "main"
        && is_void
        && source.has_modifier(method, Kind::LiteralPublic)
        && source.has_modifier(method, Kind::LiteralStatic)
        && takes_strings(source, method)
}

fn takes_strings(source: &Source<'_, '_>, method: Ref) -> bool {
    let Some(all) = source.child(method, Kind::Parameters) else {
        return false;
    };
    let mut parameters = source.children(all);
    let (Some(only), None) = (parameters.next(), parameters.next()) else {
        return false;
    };
    let Some(class) = source.child(only, Kind::Type) else {
        return false;
    };
    let is_string = source
        .first(class)
        .is_some_and(|name| matches!(source.dotted(name).as_str(), "String" | "java.lang.String"));
    let arrays = source.count(class, Kind::ArrayDeclarator);
    is_string && (arrays == 1 || arrays == 0 && source.has(only, Kind::Ellipsis))
}
