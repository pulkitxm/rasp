use super::super::super::super::javadoc::{Doc, Kind as Part};
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::{Found, Source};
use super::docs::Reader;
use super::method::{names, type_parameters};
use super::scope::{Scope, Scopes, is_type};
use super::tags::{Names, argument, content};
use super::{UNREADABLE, only_tight};
use std::sync::Arc;

pub(super) const TYPES: [Kind; 5] = [
    Kind::InterfaceDef,
    Kind::ClassDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::RecordDef,
];

const KNOWN: [&str; 16] = [
    "author",
    "deprecated",
    "exception",
    "hidden",
    "param",
    "provides",
    "return",
    "see",
    "serial",
    "serialData",
    "serialField",
    "since",
    "throws",
    "uses",
    "version",
    "",
];

struct Settings {
    allows_missing: bool,
    allows_unknown: bool,
    formats: [(&'static str, Option<Pattern>); 2],
}

pub(super) fn javadoc_type(options: &mut Options<'_>) -> Check {
    only_tight(options);
    let kinds = options.tokens(&TYPES, &[]);
    let scopes = Scopes::new(options, Scope::Private);
    let annotations = options.words("allowedAnnotations", "Generated");
    let settings = Settings {
        allows_missing: options.flag("allowMissingParamTags", false),
        allows_unknown: options.flag("allowUnknownTags", false),
        formats: [
            ("author", options.optional_pattern("authorFormat")),
            ("version", options.optional_pattern("versionFormat")),
        ],
    };
    let is_wanted: Reader = Arc::new(move |source, at| {
        kinds.has(source.kind(at))
            && scopes.has(source, at)
            && !source.is_annotated(at, &annotations)
    });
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

impl Settings {
    fn check(&self, source: &Source<'_, '_>, at: Ref, doc: &Doc<'_>, found: &mut Found<'_>) {
        let mut above = source.tree.ancestors(at);
        if !above.any(|above| is_type(source.kind(above))) {
            self.formats(source, at, doc, found);
        }
        let components = source.child(at, Kind::RecordComponents);
        let components = names(source, components, Kind::RecordComponentDef);
        let types = type_parameters(source, at);
        let text = |at: &Ref| source.text(*at);
        let mut wanted = Names::new(components.iter().map(text), types.iter().map(text));
        for (index, block) in doc.nodes.iter().enumerate() {
            if block.kind != Part::Block {
                continue;
            }
            let tag = doc.tag(block);
            if tag == "param" {
                let name = argument(doc, index);
                if !name.is_some_and(|name| wanted.take(name)) {
                    let name = name.unwrap_or_default();
                    found.text(block.start, format!("There is no parameter `{name}`"));
                }
            } else if !self.allows_unknown && !KNOWN.contains(&tag) {
                found.text(block.start, format!("There is no block tag `@{tag}`"));
            }
        }
        if self.allows_missing {
            return;
        }
        let components = components.iter().map(text);
        for name in components.filter(|name| wanted.has(name)) {
            found.node(source, at, format!("Describe `{name}` with `@param`"));
        }
        for name in types.iter().map(text).filter(|name| wanted.has_type(name)) {
            found.node(source, at, format!("Describe `<{name}>` with `@param`"));
        }
    }

    fn formats(&self, source: &Source<'_, '_>, at: Ref, doc: &Doc<'_>, found: &mut Found<'_>) {
        for (tag, format) in &self.formats {
            let Some(format) = format else {
                continue;
            };
            let blocks = doc.blocks().filter(|(_, block)| doc.tag(block) == *tag);
            let texts: Vec<&str> = blocks.map(|(index, _)| content(doc, index)).collect();
            if texts.is_empty() {
                found.node(source, at, format!("Add the tag `@{tag}`"));
            } else if texts.iter().any(|text| !format.finds(text)) {
                found.node(
                    source,
                    at,
                    format!("The text of `@{tag}` has the wrong format"),
                );
            }
        }
    }
}
