use crate::ast::{Data, Id};
use crate::lint::pmd::conditionals::is_getter;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::table::{self, Entry};
use crate::lint::pmd::types::{ClassId, MethodId, Sig, Ty};
use crate::lint::pmd::typing::declared_nodes;
use crate::lint::pmd::{File, Violation, tree};
use std::collections::BTreeMap;

const UNUSED: Kind = ("UnusedReturnValue", 3);
const CHECKED: &str = "CheckReturnValue";
const IGNORABLE: &str = "CanIgnoreReturnValue";

const CHECKED_PACKAGES: &[&str] = &[
    "com.google.common.base",
    "com.google.common.cache",
    "com.google.common.collect",
    "com.google.common.escape",
    "com.google.common.eventbus",
    "com.google.common.graph",
    "com.google.common.hash",
    "com.google.common.html",
    "com.google.common.io",
    "com.google.common.math",
    "com.google.common.net",
    "com.google.common.primitives",
    "com.google.common.reflect",
    "com.google.common.util.concurrent",
    "com.google.common.xml",
    "com.google.gson",
    "com.google.gson.annotations",
    "com.google.gson.internal",
    "com.google.gson.reflect",
    "com.google.gson.stream",
];

pub(crate) const PURE: &[&str] = &[
    "_#toString()",
    "_#hashCode()",
    "_#equals(java.lang.Object)",
    "java.lang.String#_(_*)",
    "java.util.stream.Stream#_(_*)",
    "java.util.stream.IntStream#_(_*)",
    "java.util.stream.LongStream#_(_*)",
    "java.util.stream.DoubleStream#_(_*)",
    "java.util.Collection#contains(_)",
    "java.util.Collection#size()",
    "java.util.List#get(int)",
    "java.util.Map#get(_)",
    "java.lang.Iterable#iterator()",
    "java.lang.Comparable#compareTo(_)",
    "java.math.BigDecimal#_(_*)",
    "java.math.BigInteger#_(_*)",
    "java.time.temporal.Temporal#_(_*)",
    "java.time.Duration#_(_*)",
    "java.time.Period#_(_*)",
];

const COUNTING: &[&str] = &[
    "java.io.InputStream#skip(long)",
    "java.io.InputStream#read(byte[])",
    "java.io.InputStream#read(byte[],int,int)",
];

pub(super) fn unused(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    let mut nodes = None;
    for (id, node) in file.nodes() {
        let Data::ExpressionStatement { expr } = node.data else {
            continue;
        };
        if !tree::is_whole(file, id) {
            continue;
        }
        let call = tree::strip(file, expr);
        let Some((target, name, args)) = tree::called(file, call) else {
            continue;
        };
        let sig = types.call(call).sig;
        let nodes = nodes.get_or_insert_with(|| declared_nodes(file));
        let is_verified = target.is_some_and(|target| {
            types.matches(tree::strip(file, target), "org.mockito.Mockito#verify(_*)")
        });
        if is_verified
            || !(is_checked(file, nodes, &sig)
                || is_pure(file, call, name, args, &sig)
                || COUNTING.iter().any(|pattern| types.matches(call, pattern)))
        {
            continue;
        }
        let owner = types.canonical_name(sig.owner);
        let owner = owner.as_deref().unwrap_or("null");
        let name = types.method(sig.sym).name;
        let message = format!("Result of '{owner}.{name}()' is ignored.");
        report(file, found, UNUSED, tree::location(file, call), message);
    }
}

pub(crate) fn is_pure(file: &File<'_>, call: Id, name: &str, args: &[Id], sig: &Sig) -> bool {
    if sig.ret == Ty::VOID {
        return false;
    }
    let types = file.types();
    let is_known_getter = args.is_empty() && is_getter(name) && {
        let package = types
            .class_of(sig.owner)
            .map(|class| types.class(class).package);
        package.is_some_and(|package| {
            package.starts_with("java.")
                && !package.starts_with("java.nio")
                && !package.starts_with("java.net")
        }) && !matches!(name, "getAndIncrement" | "getAndDecrement" | "getNextEntry")
    };
    is_known_getter
        || sig.ret != Ty::UNKNOWN && PURE.iter().any(|pattern| types.matches(call, pattern))
}

fn is_checked(file: &File<'_>, nodes: &BTreeMap<ClassId, Id>, sig: &Sig) -> bool {
    if sig.ret == Ty::VOID || sig.sym == MethodId::UNRESOLVED {
        return false;
    }
    let types = file.types();
    let method = method_annotations(file, sig.sym);
    if method.iter().any(|name| name == CHECKED) {
        return true;
    }
    let Some(class) = types.class_of(sig.owner) else {
        return false;
    };
    if method.iter().any(|name| name == IGNORABLE) {
        return false;
    }
    let owner = match nodes.get(&class) {
        Some(node) => written(file, *node),
        None => entry(file, class).map_or_else(Vec::new, |entry| compiled(entry.header)),
    };
    owner.iter().any(|name| name == CHECKED)
        || CHECKED_PACKAGES.contains(&types.class(class).package.as_str())
            && !owner.iter().any(|name| name == IGNORABLE)
}

fn written(file: &File<'_>, declaration: Id) -> Vec<String> {
    let modifiers = tree::modifiers(file, declaration);
    let annotations = modifiers.map_or(&[][..], |modifiers| tree::annotations(file, modifiers));
    let names = annotations.iter().filter_map(|id| match file.data(*id) {
        Data::Annotation { ty, .. } => tree::simple_name(file, *ty).map(str::to_owned),
        _ => None,
    });
    names.collect()
}

fn compiled(text: &str) -> Vec<String> {
    let names = text.split(" @").skip(1);
    names
        .filter_map(|name| name.rsplit(['/', '$']).next())
        .map(str::to_owned)
        .collect()
}

fn entry(file: &File<'_>, class: ClassId) -> Option<Entry> {
    table::find(&file.types().class(class).binary.replace('.', "/"))
}

fn method_annotations(file: &File<'_>, sym: MethodId) -> Vec<String> {
    let types = file.types();
    let method = types.method(sym);
    if let Some(node) = method.declaration {
        return written(file, node);
    }
    let methods = types.declared_methods(method.owner);
    let Some(index) = methods.iter().position(|(other, _)| *other == sym) else {
        return Vec::new();
    };
    entry(file, method.owner)
        .and_then(|entry| {
            let is_method = |member: &table::Member| member.kind == b'M' && member.name != "<init>";
            entry.members().filter(is_method).nth(index)
        })
        .map_or_else(Vec::new, |member| compiled(member.rest))
}
