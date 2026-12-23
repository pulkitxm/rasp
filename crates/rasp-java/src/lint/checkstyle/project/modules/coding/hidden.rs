use std::collections::HashSet;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::super::super::pattern::Pattern;
use super::super::super::source::Source;

const TOKENS: [Kind; 5] = [
    Kind::VariableDef,
    Kind::ParameterDef,
    Kind::PatternVariableDef,
    Kind::Lambda,
    Kind::RecordComponentDef,
];

struct Settings {
    tokens: Kinds,
    ignored: Option<Pattern>,
    skips_constructors: bool,
    skips_abstract_methods: bool,
    skips_setters: bool,
    allows_chained_setters: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Context {
    is_in_interface: bool,
    is_in_anonymous_class: bool,
    is_static: bool,
    member_is_static: Option<bool>,
}

struct Fields<'s> {
    is_static_class: bool,
    of_class: HashSet<&'s str>,
    of_instance: HashSet<&'s str>,
}

struct Level {
    owner: Ref,
    context: Context,
    has_fields: bool,
}

pub(super) fn hidden_field(options: &mut Options<'_>) -> Check {
    let settings = Settings {
        tokens: options.tokens(&TOKENS, &[]),
        ignored: options.optional_pattern("ignoreFormat"),
        skips_constructors: options.flag("ignoreConstructorParameter", false),
        skips_abstract_methods: options.flag("ignoreAbstractMethods", false),
        skips_setters: options.flag("ignoreSetter", false),
        allows_chained_setters: options.flag("setterCanReturnItsClass", false),
    };
    Box::new(move |source, found| {
        let mut levels: Vec<Level> = Vec::new();
        let mut classes: Vec<Fields<'_>> = Vec::new();
        let mut next = Some(source.tree.root());
        while let Some(at) = next {
            let outer = levels
                .last()
                .map_or_else(Context::default, |level| level.context);
            if let Some(name) = declared(source, at, outer, &settings) {
                let text = source.text(name);
                if is_field(text, outer, &classes) && !is_excused(source, at, text, &settings) {
                    found.node(source, name, format!("'{text}' hides a field."));
                }
            }
            let inner = inside(source, at, outer);
            let fields = fields(source, at);
            if inner != outer || fields.is_some() {
                levels.push(Level {
                    owner: at,
                    context: inner,
                    has_fields: fields.is_some(),
                });
                classes.extend(fields);
            }
            next = source.first(at).or_else(|| {
                let mut done = at;
                loop {
                    if let Some(level) = levels.pop_if(|level| level.owner == done)
                        && level.has_fields
                    {
                        drop(classes.pop());
                    }
                    if let Some(sibling) = source.next(done) {
                        break Some(sibling);
                    }
                    done = source.parent(done)?;
                }
            });
        }
    })
}

fn declared(
    source: &Source<'_, '_>,
    at: Ref,
    context: Context,
    settings: &Settings,
) -> Option<Ref> {
    let kind = source.kind(at);
    if !settings.tokens.has(kind) {
        return None;
    }
    let is_local = match kind {
        Kind::Lambda => {
            return source
                .first(at)
                .filter(|name| source.kind(*name) == Kind::Ident);
        }
        Kind::VariableDef => !matches!(
            source.parent_kind(at),
            Some(Kind::Objblock | Kind::CompilationUnit | Kind::CompactCompilationUnit)
        ),
        Kind::ParameterDef | Kind::PatternVariableDef => true,
        _ => false,
    };
    if !is_local || context.is_in_interface {
        return None;
    }
    let name = source.child(at, Kind::Ident)?;
    let is_ignored = settings
        .ignored
        .as_ref()
        .is_some_and(|ignored| ignored.finds(source.text(name)));
    (!is_ignored).then_some(name)
}

fn inside(source: &Source<'_, '_>, at: Ref, outer: Context) -> Context {
    let mut inner = outer;
    match source.kind(at) {
        Kind::VariableDef => {
            inner.is_static = source.has_modifier(at, Kind::LiteralStatic);
            inner.member_is_static = Some(inner.is_static);
        }
        Kind::StaticInit => {
            inner.is_static = true;
            inner.member_is_static = Some(true);
        }
        Kind::MethodDef => {
            inner.is_static = outer
                .member_is_static
                .unwrap_or_else(|| source.has_modifier(at, Kind::LiteralStatic));
            inner.member_is_static = Some(inner.is_static);
        }
        Kind::InterfaceDef | Kind::AnnotationDef => inner.is_in_interface = true,
        Kind::ClassDef | Kind::EnumDef | Kind::RecordDef | Kind::EnumConstantDef => {
            inner.is_in_interface = false;
            if !outer.is_in_anonymous_class {
                inner.member_is_static = None;
            }
        }
        Kind::LiteralNew => {
            inner.is_in_interface = false;
            inner.is_in_anonymous_class |= source.has(at, Kind::Objblock);
        }
        _ => {}
    }
    inner
}

fn fields<'s>(source: &Source<'_, 's>, at: Ref) -> Option<Fields<'s>> {
    let is_static_class = match source.kind(at) {
        Kind::EnumDef | Kind::RecordDef => true,
        Kind::ClassDef => {
            let owner = source.parent(at).and_then(|body| source.parent(body));
            source.has_modifier(at, Kind::LiteralStatic)
                || owner.is_some_and(|owner| {
                    matches!(
                        source.kind(owner),
                        Kind::InterfaceDef | Kind::AnnotationDef
                    )
                })
        }
        Kind::EnumConstantDef | Kind::CompactCompilationUnit => false,
        _ => return None,
    };
    let body = if source.kind(at) == Kind::CompactCompilationUnit {
        at
    } else {
        source.child(at, Kind::Objblock)?
    };
    let mut all = Fields {
        is_static_class,
        of_class: HashSet::new(),
        of_instance: HashSet::new(),
    };
    for member in source.children(body) {
        if source.kind(member) == Kind::VariableDef {
            let group = if source.has_modifier(member, Kind::LiteralStatic) {
                &mut all.of_class
            } else {
                &mut all.of_instance
            };
            _ = group.insert(source.name(member));
        }
    }
    if let Some(components) = source.child(at, Kind::RecordComponents) {
        let names = source
            .children(components)
            .filter(|part| source.kind(*part) == Kind::RecordComponentDef)
            .map(|component| source.name(component));
        all.of_instance.extend(names);
    }
    Some(all)
}

fn is_field(name: &str, context: Context, classes: &[Fields<'_>]) -> bool {
    if classes.iter().any(|class| class.of_class.contains(name)) {
        return true;
    }
    if context.is_static {
        return false;
    }
    for class in classes.iter().rev() {
        if class.of_instance.contains(name) {
            return true;
        }
        if class.is_static_class {
            break;
        }
    }
    false
}

fn is_excused(source: &Source<'_, '_>, at: Ref, name: &str, settings: &Settings) -> bool {
    if source.kind(at) != Kind::ParameterDef {
        return false;
    }
    let Some(parameters) = source
        .parent(at)
        .filter(|list| source.kind(*list) == Kind::Parameters)
    else {
        return false;
    };
    let Some(owner) = source.parent(parameters) else {
        return false;
    };
    match source.kind(owner) {
        Kind::CtorDef => settings.skips_constructors,
        Kind::MethodDef => {
            (settings.skips_abstract_methods && source.has_modifier(owner, Kind::Abstract))
                || (settings.skips_setters
                    && source.count(parameters, Kind::ParameterDef) == 1
                    && is_setter(source, owner, name, settings.allows_chained_setters))
        }
        _ => false,
    }
}

fn is_setter(source: &Source<'_, '_>, method: Ref, name: &str, allows_chained: bool) -> bool {
    if source.name(method) != setter_name(name) {
        return false;
    }
    let returned = source
        .child(method, Kind::Type)
        .and_then(|written| source.first(written));
    returned.is_some_and(|returned| match source.kind(returned) {
        Kind::LiteralVoid => true,
        Kind::Ident => {
            allows_chained
                && source.tree.ancestors(method).any(|above| {
                    matches!(source.kind(above), Kind::ClassDef | Kind::EnumDef)
                        && source.name(above) == source.text(returned)
                })
        }
        _ => false,
    })
}

fn setter_name(field: &str) -> String {
    let mut letters = field.chars();
    let first = letters.next();
    if letters.next().is_some_and(char::is_uppercase) {
        return format!("set{field}");
    }
    let capital = first.into_iter().flat_map(char::to_uppercase);
    let rest = field.chars().skip(1);
    "set".chars().chain(capital).chain(rest).collect()
}
