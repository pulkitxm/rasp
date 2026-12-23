use super::super::super::super::javadoc::{Doc, Kind as Part, is_empty};
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::docs::Reader;
use super::scope::{Access, declared};
use super::tags::{Names, argument, is_inline};
use super::{UNREADABLE, only_tight};
use std::collections::HashSet;
use std::sync::Arc;

const METHODS: [Kind; 4] = [
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::AnnotationFieldDef,
    Kind::CompactCtorDef,
];

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
struct Settings {
    allows_missing_params: bool,
    allows_missing_return: bool,
    allows_inline_return: bool,
    reads_throws: bool,
    annotations: Vec<String>,
}

pub(super) fn javadoc_method(options: &mut Options<'_>) -> Check {
    only_tight(options);
    let kinds = options.tokens(&METHODS, &[]);
    let access = Access::new(options);
    let settings = Settings {
        allows_missing_params: options.flag("allowMissingParamTags", false),
        allows_missing_return: options.flag("allowMissingReturnTag", false),
        allows_inline_return: options.flag("allowInlineReturn", false),
        reads_throws: options.flag("validateThrows", false),
        annotations: options.words("allowedAnnotations", "Override"),
    };
    let is_wanted: Reader =
        Arc::new(move |source, at| kinds.has(source.kind(at)) && is_checked(source, at, &access));
    options.reads(Arc::clone(&is_wanted));
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !is_wanted(source, at) {
                continue;
            }
            let Some(comment) = source.comments().of(source, at) else {
                continue;
            };
            match &*comment.parsed {
                Ok(doc) => settings.check(source, at, doc, found),
                Err(wrong) => found.line(source.file.line(*wrong), UNREADABLE),
            }
        }
    })
}

fn is_checked(source: &Source<'_, '_>, at: Ref, access: &Access) -> bool {
    if !access.has(declared(source, at)) {
        return false;
    }
    let mut above = source.tree.ancestors(at);
    let outer = above.find(|above| {
        matches!(
            source.kind(*above),
            Kind::ClassDef
                | Kind::InterfaceDef
                | Kind::EnumDef
                | Kind::AnnotationDef
                | Kind::LiteralNew
        )
    });
    outer.is_some_and(|outer| {
        source.kind(outer) != Kind::LiteralNew && access.has(declared(source, outer))
    })
}

fn parameters(source: &Source<'_, '_>, at: Ref) -> Vec<Ref> {
    let (list, kind) = if source.kind(at) == Kind::CompactCtorDef {
        let record = source.parent(at).and_then(|body| source.parent(body));
        let list = record.and_then(|record| source.child(record, Kind::RecordComponents));
        (list, Kind::RecordComponentDef)
    } else {
        (source.child(at, Kind::Parameters), Kind::ParameterDef)
    };
    names(source, list, kind)
}

pub(super) fn names(source: &Source<'_, '_>, list: Option<Ref>, kind: Kind) -> Vec<Ref> {
    let all = list.into_iter().flat_map(|list| source.tree.children(list));
    all.filter(|at| source.kind(*at) == kind)
        .filter_map(|at| source.child(at, Kind::Ident))
        .collect()
}

pub(super) fn type_parameters(source: &Source<'_, '_>, at: Ref) -> Vec<Ref> {
    let list = source.child(at, Kind::TypeParameters);
    names(source, list, Kind::TypeParameter)
}

fn has_value(source: &Source<'_, '_>, at: Ref) -> bool {
    source.child(at, Kind::Type).is_some_and(|ty| {
        let only = source.first(ty);
        !source.is(only, Kind::LiteralVoid)
    })
}

fn is_inheritable(source: &Source<'_, '_>, at: Ref) -> bool {
    source.kind(at) == Kind::MethodDef
        && !source.has_modifier(at, Kind::LiteralStatic)
        && !source.has_modifier(at, Kind::LiteralPrivate)
}

fn simple(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn missing_throws(source: &Source<'_, '_>, at: Ref, doc: &Doc<'_>, found: &mut Found<'_>) {
    let blocks = doc.nodes.iter().enumerate();
    let blocks = blocks.filter(|(_, node)| {
        node.kind == Part::Block && matches!(doc.tag(node), "throws" | "exception")
    });
    let mut known: HashSet<String> = blocks
        .filter_map(|(index, _)| argument(doc, index))
        .map(|name| simple(name).to_owned())
        .collect();
    let clause = source.child(at, Kind::LiteralThrows);
    let named = clause
        .into_iter()
        .flat_map(|clause| source.children(clause));
    let named = named.filter(|name| matches!(source.kind(*name), Kind::Ident | Kind::Dot));
    let named: Vec<(Ref, String)> = named.map(|name| (name, source.dotted(name))).collect();
    let mut report = |place: Ref, name: &str| {
        let message = format!("Describe `{name}` with `@throws`");
        found.token(source.leftmost(place), message);
    };
    for (place, name) in &named {
        if !known.contains(simple(name)) {
            report(*place, name);
        }
    }
    known.extend(named.iter().map(|(_, name)| simple(name).to_owned()));
    let body = source.child(at, Kind::Slist);
    for (place, name) in body.into_iter().flat_map(|body| thrown(source, body)) {
        if known.insert(simple(&name).to_owned()) {
            report(place, &name);
        }
    }
}

fn thrown(source: &Source<'_, '_>, body: Ref) -> Vec<(Ref, String)> {
    let mut all = Vec::new();
    let mut open: Vec<Ref> = vec![body];
    while let Some(at) = open.pop() {
        match source.kind(at) {
            Kind::Lambda | Kind::Objblock => continue,
            Kind::LiteralThrow => {
                let made = source.first(at).and_then(|expr| source.first(expr));
                let made = made.filter(|made| source.kind(*made) == Kind::LiteralNew);
                if let Some(name) = made.and_then(|made| source.first(made)) {
                    all.push((name, source.dotted(name)));
                }
            }
            _ => {}
        }
        let catches = source.kind(at) == Kind::LiteralTry && source.has(at, Kind::LiteralCatch);
        let inside = source.children(at);
        let inside = inside.filter(|child| !catches || source.kind(*child) != Kind::Slist);
        let inside: Vec<Ref> = inside.collect();
        open.extend(inside.into_iter().rev());
    }
    all
}

enum Tag {
    Inherit,
    Return,
    Param,
    Other,
}

impl Settings {
    fn tags(&self, doc: &Doc<'_>) -> Vec<(usize, Tag)> {
        let mut tags = Vec::new();
        for (index, node) in doc.nodes.iter().enumerate() {
            let tag = match node.kind {
                Part::Inline if is_inline(doc, node, "inheritDoc") => Tag::Inherit,
                Part::Inline
                    if self.allows_inline_return
                        && is_inline(doc, node, "return")
                        && node.last > index + 1 =>
                {
                    Tag::Return
                }
                Part::Block => match doc.tag(node) {
                    "return" if !is_empty(doc, index) => Tag::Return,
                    "param" if argument(doc, index).is_some() => Tag::Param,
                    "throws" | "exception" => Tag::Other,
                    _ => continue,
                },
                _ => continue,
            };
            tags.push((index, tag));
        }
        tags
    }

    fn check(&self, source: &Source<'_, '_>, at: Ref, doc: &Doc<'_>, found: &mut Found<'_>) {
        let tags = self.tags(doc);
        if let [(_, Tag::Inherit)] = tags[..] {
            if !is_inheritable(source, at) {
                found.node(
                    source,
                    at,
                    "Nothing can be inherited here, write the comment",
                );
            }
            return;
        }
        let params = parameters(source, at);
        let types = type_parameters(source, at);
        let text = |at: &Ref| source.text(*at);
        let mut names = Names::new(params.iter().map(text), types.iter().map(text));
        let returns = has_value(source, at);
        let mut is_inherited = false;
        let mut returned = false;
        for (index, tag) in &tags {
            let start = doc.nodes[*index].start;
            match tag {
                Tag::Inherit => is_inherited = true,
                Tag::Return if !returns => {
                    let line = source.file.line(start);
                    found.line(line, "This method returns nothing, remove `@return`");
                }
                Tag::Return if returned => found.text(start, "Keep only one `@return`"),
                Tag::Return => returned = true,
                Tag::Param if source.kind(at) == Kind::AnnotationFieldDef => {
                    let line = source.file.line(start);
                    found.line(line, "An annotation element has no parameters");
                }
                Tag::Param => {
                    let name = argument(doc, *index).unwrap_or_default();
                    if !names.take(name) {
                        found.text(start, format!("There is no parameter `{name}`"));
                    }
                }
                Tag::Other if source.kind(at) == Kind::AnnotationFieldDef => {
                    found.line(0, "An annotation element throws nothing");
                }
                Tag::Other => {}
            }
        }
        let is_element = source.kind(at) == Kind::AnnotationFieldDef;
        if !is_element && (is_inherited || source.is_annotated(at, &self.annotations)) {
            return;
        }
        if returns && !returned && !self.allows_missing_return {
            found.line(source.line(at), "Describe the result with `@return`");
        }
        if self.reads_throws {
            missing_throws(source, at, doc, found);
        }
        if self.allows_missing_params {
            return;
        }
        let missing = params.iter().filter(|name| names.has(source.text(**name)));
        let types = types
            .iter()
            .filter(|name| names.has_type(source.text(**name)));
        for name in missing.chain(types) {
            let message = format!("Describe `{}` with `@param`", source.text(*name));
            let is_compact = source.kind(at) == Kind::CompactCtorDef;
            found.node(source, if is_compact { at } else { *name }, message);
        }
    }
}
