use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::Check;

struct Class {
    path: Vec<String>,
    at: Option<Ref>,
    is_extended: bool,
}

#[derive(Default)]
struct Classes {
    package: Vec<String>,
    paths: BTreeMap<Ref, Vec<String>>,
    all: Vec<Class>,
    by_path: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
}

const TYPES: [Kind; 5] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::RecordDef,
    Kind::AnnotationDef,
];

impl Classes {
    fn declare(&mut self, source: &Source<'_, '_>, at: Ref) {
        let name = source.name(at).to_owned();
        let mut path = self.context(source, at).to_vec();
        path.push(name.clone());
        if source.kind(at) == Kind::ClassDef {
            let own = Some(at).filter(|at| should_be_final(source, *at));
            let known = self.by_path.get(&path.join("."));
            if let Some(class) = known.and_then(|index| self.all.get_mut(*index)) {
                class.at = own;
            } else {
                let index = self.all.len();
                _ = self.by_path.insert(path.join("."), index);
                self.by_name.entry(name).or_default().push(index);
                self.all.push(Class {
                    path: path.clone(),
                    at: own,
                    is_extended: false,
                });
            }
        }
        drop(self.paths.insert(at, path));
    }

    fn context(&self, source: &Source<'_, '_>, at: Ref) -> &[String] {
        source
            .above(at, &TYPES)
            .and_then(|above| self.paths.get(&above))
            .unwrap_or(&self.package)
    }

    fn extend(&mut self, name: &str, context: &[String]) {
        let last = name.rsplit('.').next().unwrap_or(name);
        let parts: Vec<&str> = name.split('.').collect();
        let candidates = self.by_name.get(last).into_iter().flatten();
        let best = candidates
            .filter_map(|index| self.all.get(*index).map(|class| (*index, class)))
            .filter(|(_, class)| ends_with(&class.path, &parts))
            .min_by_key(|(_, class)| {
                let outer = class.path.len() - 1;
                let pairs = class.path.iter().take(outer).zip(context);
                let shared = pairs.take_while(|(a, b)| a == b).count();
                (std::cmp::Reverse(shared), class.path.len())
            })
            .map(|(index, _)| index);
        if let Some(class) = best.and_then(|index| self.all.get_mut(index)) {
            class.is_extended = true;
        }
    }
}

fn ends_with(path: &[String], parts: &[&str]) -> bool {
    path.len() >= parts.len()
        && path
            .iter()
            .rev()
            .zip(parts.iter().rev())
            .all(|(a, b)| a == b)
}

fn should_be_final(source: &Source<'_, '_>, class: Ref) -> bool {
    let body = source.child(class, Kind::Objblock);
    let mut constructors = body
        .into_iter()
        .flat_map(|body| source.children(body))
        .filter(|at| source.kind(*at) == Kind::CtorDef)
        .peekable();
    let is_closed = match constructors.peek() {
        Some(_) => constructors.all(|at| source.has_modifier(at, Kind::LiteralPrivate)),
        None => source.has_modifier(class, Kind::LiteralPrivate),
    };
    is_closed
        && !source.has_modifier(class, Kind::Final)
        && !source.has_modifier(class, Kind::Abstract)
}

fn parent_name(source: &Source<'_, '_>, at: Ref) -> Option<String> {
    let name = match source.kind(at) {
        Kind::ClassDef => source.first(source.child(at, Kind::ExtendsClause)?)?,
        Kind::LiteralNew => {
            let parent = source.parent(at)?;
            let is_whole = source.kind(parent) == Kind::Expr && source.first(parent) == Some(at);
            _ = source.child(at, Kind::Objblock).filter(|_| is_whole)?;
            source.first(at)?
        }
        _ => return None,
    };
    Some(source.dotted(name))
}

pub(super) fn final_class(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let mut classes = Classes::default();
        let mut parents = BTreeSet::new();
        for at in source.tree.walk() {
            let kind = source.kind(at);
            if kind == Kind::PackageDef {
                let name = source.child(at, Kind::Dot);
                let name = name.or_else(|| source.child(at, Kind::Ident));
                let name = name.map_or(String::new(), |name| source.dotted(name));
                classes.package = name.split('.').map(str::to_owned).collect();
            }
            if let Some(name) = parent_name(source, at) {
                _ = parents.insert((name, classes.context(source, at).to_vec()));
            }
            if TYPES.contains(&kind) {
                classes.declare(source, at);
            }
        }
        for (name, context) in parents {
            classes.extend(&name, &context);
        }
        for class in classes.all {
            if let Some(at) = class.at.filter(|_| !class.is_extended) {
                found.node(source, at, "Declare this class final");
            }
        }
    })
}
