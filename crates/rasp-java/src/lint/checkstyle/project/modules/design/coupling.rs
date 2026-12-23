use std::collections::{HashMap, HashSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::{Found, Source};

const KNOWN_CLASSES: &str = "ArrayIndexOutOfBoundsException, ArrayList, Boolean, Byte, \
    Character, Class, Collection, Deprecated, Deque, Double, DoubleStream, EnumSet, Exception, \
    Float, FunctionalInterface, HashMap, HashSet, IllegalArgumentException, \
    IllegalStateException, IndexOutOfBoundsException, IntStream, Integer, LinkedHashMap, \
    LinkedHashSet, LinkedList, List, Long, LongStream, Map, NullPointerException, Object, \
    Optional, OptionalDouble, OptionalInt, OptionalLong, Override, Queue, RuntimeException, \
    SafeVarargs, SecurityException, Set, Short, SortedMap, SortedSet, Stream, String, \
    StringBuffer, StringBuilder, SuppressWarnings, Throwable, TreeMap, TreeSet, \
    UnsupportedOperationException, Void, boolean, byte, char, double, float, int, long, short, \
    var, void";

struct Coupling {
    most: usize,
    only_created: bool,
    classes: HashSet<String>,
    packages: HashSet<String>,
    patterns: Vec<Pattern>,
}

struct Owner {
    at: Ref,
    names: HashSet<String>,
}

pub(super) fn created_classes(options: &mut Options<'_>) -> Check {
    build(options, 7, true)
}

pub(super) fn used_classes(options: &mut Options<'_>) -> Check {
    build(options, 20, false)
}

fn build(options: &mut Options<'_>, most: usize, only_created: bool) -> Check {
    let coupling = Coupling {
        most: options.number("max", most),
        only_created,
        classes: options
            .words("excludedClasses", KNOWN_CLASSES)
            .into_iter()
            .collect(),
        packages: options.words("excludedPackages", "").into_iter().collect(),
        patterns: options.patterns("excludeClassesRegexps", "^$"),
    };
    Box::new(move |source, found| coupling.check(source, found))
}

impl Coupling {
    fn check(&self, source: &Source<'_, '_>, found: &mut Found<'_>) {
        let imports = imports(source);
        let package = source
            .all(Kind::PackageDef)
            .next()
            .map(|package| source.join(&source.full_name(package)));
        let mut owners: Vec<Owner> = Vec::new();
        let mut open = vec![(source.tree.root(), None)];
        while let Some((at, mut owner)) = open.pop() {
            if self.is_owner(source.kind(at)) {
                owner = Some(owners.len());
                owners.push(Owner {
                    at,
                    names: HashSet::new(),
                });
            }
            if let Some(owner) = owner.and_then(|owner| owners.get_mut(owner)) {
                owner.names.extend(self.names(source, at));
            }
            open.extend(source.children(at).map(|child| (child, owner)));
        }
        for owner in owners {
            let own = source.name(owner.at);
            let full = match &package {
                Some(package) => format!("{package}.{own}"),
                None => own.to_owned(),
            };
            let names = owner.names.iter();
            let count = names
                .filter(|name| **name != own && **name != full && self.counts(name, &imports))
                .count();
            if count > self.most {
                let message = format!("`{own}` depends on {count} classes");
                found.node(source, owner.at, message);
            }
        }
    }

    const fn is_owner(&self, kind: Kind) -> bool {
        match kind {
            Kind::ClassDef | Kind::InterfaceDef | Kind::EnumDef | Kind::RecordDef => true,
            Kind::AnnotationDef => !self.only_created,
            _ => false,
        }
    }

    fn counts(&self, name: &str, imports: &HashMap<&str, String>) -> bool {
        let package = match name.rsplit_once('.') {
            Some((package, _)) => Some(package),
            None => imports.get(name).map(String::as_str),
        };
        let is_basic = |package: &str| package == "java.lang" || package.starts_with("java.lang.");
        !self.classes.contains(name)
            && !package.is_some_and(is_basic)
            && !package.is_some_and(|package| self.packages.contains(package))
            && !self.patterns.iter().any(|pattern| pattern.is_match(name))
    }

    fn names(&self, source: &Source<'_, '_>, at: Ref) -> Vec<String> {
        let kind = source.kind(at);
        if kind == Kind::LiteralNew {
            return created(source, at).into_iter().collect();
        }
        if self.only_created {
            return Vec::new();
        }
        match kind {
            Kind::Type | Kind::ExtendsClause | Kind::ImplementsClause | Kind::LiteralThrows => {
                let children = source.children(at);
                children.filter_map(|child| name(source, child)).collect()
            }
            Kind::Annotation if is_on_later_alternative(source, at) => Vec::new(),
            Kind::Annotation if source.has(at, Kind::Dot) => vec![".".to_owned()],
            Kind::Annotation => vec![source.name(at).to_owned()],
            _ => Vec::new(),
        }
    }
}

fn is_on_later_alternative(source: &Source<'_, '_>, annotation: Ref) -> bool {
    let list = source.parent(annotation);
    let before = list.and_then(|list| source.previous(list));
    source.is(before, Kind::Bor)
}

fn imports<'s>(source: &Source<'_, 's>) -> HashMap<&'s str, String> {
    let mut imports = HashMap::new();
    for import in source.all(Kind::Import) {
        let parts = source.full_name(import);
        if let Some((last, package)) = parts.split_last() {
            drop(imports.insert(source.text(*last), source.join(package)));
        }
    }
    imports
}

fn created(source: &Source<'_, '_>, at: Ref) -> Option<String> {
    let ty = match source.first(at) {
        Some(first) => first,
        None => source.first(source.parent(at)?)?,
    };
    match source.kind(ty) {
        Kind::Annotations => return None,
        Kind::TypeArguments => return Some("TYPE_ARGUMENTS".to_owned()),
        _ => {}
    }
    name(source, ty).or_else(|| Some(source.text(ty).to_owned()))
}

fn name(source: &Source<'_, '_>, at: Ref) -> Option<String> {
    let mut parts = Vec::new();
    let mut next = at;
    while source.kind(next) == Kind::Dot {
        let first = source.first(next)?;
        parts.push(source.next(first)?);
        next = first;
    }
    if source.kind(next) != Kind::Ident {
        return None;
    }
    let is_split = parts
        .iter()
        .any(|part| source.kind(*part) == Kind::Annotations);
    let mut name = source.text(next).to_owned();
    let starts_split = parts
        .last()
        .is_some_and(|part| source.kind(*part) == Kind::Annotations);
    if !starts_split && !parts.is_empty() {
        name.push('.');
    }
    let count = parts.len();
    for (index, part) in parts.into_iter().rev().enumerate() {
        match source.kind(part) {
            Kind::Annotations => continue,
            Kind::TypeArguments => name.push_str("TYPE_ARGUMENTS"),
            _ => name.push_str(source.text(part)),
        }
        if is_split || index + 1 < count {
            name.push('.');
        }
    }
    Some(name)
}
