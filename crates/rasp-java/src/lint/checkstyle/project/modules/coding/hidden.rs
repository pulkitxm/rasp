use std::collections::{BTreeMap, BTreeSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::super::super::pattern::Pattern;
use super::super::super::source::Source;
use super::TYPES;

#[derive(Default)]
struct Frame<'s> {
    name: &'s str,
    is_static: bool,
    outer: Option<Ref>,
    fields: BTreeSet<&'s str>,
    statics: BTreeSet<&'s str>,
}

struct Frames<'f, 's> {
    source: &'f Source<'f, 's>,
    all: BTreeMap<Ref, Frame<'s>>,
    owners: BTreeMap<Ref, Ref>,
}

const FRAMES: [Kind; 8] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::RecordDef,
    Kind::EnumConstantDef,
    Kind::CompilationUnit,
    Kind::CompactCompilationUnit,
];

impl<'f, 's> Frames<'f, 's> {
    fn new(source: &'f Source<'f, 's>) -> Self {
        let mut frames = Self {
            source,
            all: BTreeMap::new(),
            owners: BTreeMap::new(),
        };
        for at in source.tree.walk() {
            if FRAMES.contains(&source.kind(at)) {
                let frame = frames.frame(at);
                drop(frames.all.insert(at, frame));
            }
            if let Some(owner) = frames.owner(at) {
                _ = frames.owners.insert(at, owner);
            }
        }
        frames
    }

    fn owner(&self, at: Ref) -> Option<Ref> {
        let parent = self.source.parent(at)?;
        if self.all.contains_key(&parent) {
            return Some(parent);
        }
        self.owners.get(&parent).copied()
    }

    fn frame(&self, at: Ref) -> Frame<'s> {
        let source = self.source;
        let kind = source.kind(at);
        let mut frame = Frame {
            name: source.name(at),
            is_static: source.has_modifier(at, Kind::LiteralStatic)
                || !matches!(kind, Kind::ClassDef | Kind::EnumConstantDef),
            outer: self.owner(at),
            ..Frame::default()
        };
        if matches!(kind, Kind::InterfaceDef | Kind::AnnotationDef) {
            return frame;
        }
        let body = match kind {
            Kind::CompactCompilationUnit => Some(at),
            _ => source.child(at, Kind::Objblock),
        };
        let components = source.child(at, Kind::RecordComponents);
        for list in body.into_iter().chain(components) {
            for field in source.children(list) {
                if !matches!(
                    source.kind(field),
                    Kind::VariableDef | Kind::RecordComponentDef
                ) {
                    continue;
                }
                let is_static = source.has_modifier(field, Kind::LiteralStatic);
                let fields = if is_static {
                    &mut frame.statics
                } else {
                    &mut frame.fields
                };
                _ = fields.insert(source.name(field));
            }
        }
        frame
    }

    fn outward(&self, at: Ref) -> impl Iterator<Item = &Frame<'s>> {
        let first = self.owners.get(&at).and_then(|owner| self.all.get(owner));
        std::iter::successors(first, |frame| {
            frame.outer.and_then(|outer| self.all.get(&outer))
        })
    }

    fn hides(&self, at: Ref, name: &str) -> bool {
        let mut is_static = self.is_static(at);
        for frame in self.outward(at) {
            if frame.statics.contains(name) || (!is_static && frame.fields.contains(name)) {
                return true;
            }
            is_static |= frame.is_static;
        }
        false
    }

    fn is_static(&self, at: Ref) -> bool {
        let source = self.source;
        let mut method = None;
        for above in source.tree.ancestors(at) {
            let kind = source.kind(above);
            match (kind, method) {
                (Kind::StaticInit, None) => return true,
                (Kind::LiteralNew, _) => method = None,
                (Kind::VariableDef, None) => {
                    return source.has_modifier(above, Kind::LiteralStatic);
                }
                (Kind::MethodDef, None) => method = Some(above),
                _ => {}
            }
        }
        method.is_some_and(|method| source.has_modifier(method, Kind::LiteralStatic))
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
struct Rules {
    kinds: Kinds,
    ignored: Option<Pattern>,
    skips_setters: bool,
    skips_chains: bool,
    skips_constructors: bool,
    skips_abstract: bool,
}

pub(super) fn hidden_field(options: &mut Options<'_>) -> Check {
    let kinds = [
        Kind::VariableDef,
        Kind::ParameterDef,
        Kind::PatternVariableDef,
        Kind::Lambda,
        Kind::RecordComponentDef,
    ];
    let rules = Rules {
        kinds: options.tokens(&kinds, &[]),
        ignored: options.optional_pattern("ignoreFormat"),
        skips_setters: options.flag("ignoreSetter", false),
        skips_chains: options.flag("setterCanReturnItsClass", false),
        skips_constructors: options.flag("ignoreConstructorParameter", false),
        skips_abstract: options.flag("ignoreAbstractMethods", false),
    };
    Box::new(move |source, found| {
        let frames = Frames::new(source);
        for at in source.tree.walk() {
            let kind = source.kind(at);
            if !rules.kinds.has(kind) || !is_local(source, at) {
                continue;
            }
            let Some(name) = source.child(at, Kind::Ident) else {
                continue;
            };
            if kind == Kind::Lambda && source.first(at) != Some(name) {
                continue;
            }
            let text = source.text(name);
            let ignored = rules.ignored.as_ref().filter(|_| kind != Kind::Lambda);
            if ignored.is_some_and(|ignored| ignored.finds(text))
                || (kind == Kind::ParameterDef && rules.skips(&frames, at, text))
                || !frames.hides(at, text)
            {
                continue;
            }
            found.node(
                source,
                name,
                format!("The name `{text}` is already the name of a field of this class"),
            );
        }
    })
}

fn is_local(source: &Source<'_, '_>, at: Ref) -> bool {
    let parent = source.parent_kind(at);
    match source.kind(at) {
        Kind::Lambda => true,
        Kind::VariableDef
            if matches!(parent, Some(Kind::Objblock | Kind::CompactCompilationUnit)) =>
        {
            false
        }
        Kind::VariableDef | Kind::ParameterDef | Kind::PatternVariableDef => {
            let mut above = source.tree.ancestors(at).map(|above| source.kind(above));
            let owner = above.find(|kind| *kind == Kind::LiteralNew || TYPES.contains(kind));
            !matches!(owner, Some(Kind::InterfaceDef | Kind::AnnotationDef))
        }
        _ => false,
    }
}

impl Rules {
    fn skips(&self, frames: &Frames<'_, '_>, at: Ref, name: &str) -> bool {
        let source = frames.source;
        let list = source.parent(at);
        let Some(method) = list.and_then(|list| source.parent(list)) else {
            return false;
        };
        match source.kind(method) {
            Kind::CtorDef => self.skips_constructors && source.is(list, Kind::Parameters),
            Kind::MethodDef => {
                (self.skips_abstract && source.has_modifier(method, Kind::Abstract))
                    || (self.skips_setters && self.is_setter(frames, method, name))
            }
            _ => false,
        }
    }

    fn is_setter(&self, frames: &Frames<'_, '_>, method: Ref, name: &str) -> bool {
        let source = frames.source;
        let parameters = source.child(method, Kind::Parameters);
        let ty = source.child(method, Kind::Type);
        let Some(ty) = ty.and_then(|ty| source.first(ty)) else {
            return false;
        };
        let returns = match source.kind(ty) {
            Kind::LiteralVoid => true,
            Kind::Ident if self.skips_chains => {
                let own = source.text(ty);
                frames.outward(method).any(|frame| frame.name == own)
            }
            _ => false,
        };
        returns
            && parameters.is_some_and(|all| source.count(all, Kind::ParameterDef) == 1)
            && source.name(method).strip_prefix("set") == Some(capital(name).as_str())
    }
}

fn capital(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if !chars.clone().next().is_some_and(char::is_uppercase) => {
            first.to_uppercase().chain(chars).collect()
        }
        _ => name.to_owned(),
    }
}
