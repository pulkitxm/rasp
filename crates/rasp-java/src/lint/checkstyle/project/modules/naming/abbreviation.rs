use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::scope::{has_annotation, in_interface, is_field};
use crate::lint::checkstyle::tree::{Kind, Ref};
use crate::text::span;

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
struct Ignored {
    final_ones: bool,
    static_ones: bool,
    constants: bool,
    overridden: bool,
}

struct Limit {
    capitals: usize,
    known: Vec<String>,
}

pub(super) fn build(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::ClassDef,
            Kind::InterfaceDef,
            Kind::EnumDef,
            Kind::AnnotationDef,
            Kind::AnnotationFieldDef,
            Kind::ParameterDef,
            Kind::VariableDef,
            Kind::MethodDef,
            Kind::PatternVariableDef,
            Kind::RecordDef,
            Kind::RecordComponentDef,
        ],
        &[Kind::EnumConstantDef],
    );
    let limit = Limit {
        capitals: options.number("allowedAbbreviationLength", 3) + 1,
        known: options.words("allowedAbbreviations", ""),
    };
    let ignored = Ignored {
        final_ones: options.flag("ignoreFinal", true),
        static_ones: options.flag("ignoreStatic", true),
        constants: options.flag("ignoreStaticFinal", true),
        overridden: options.flag("ignoreOverriddenMethods", true),
    };
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !kinds.has(source.kind(at)) || ignored.has(source, at) {
                continue;
            }
            if let Some(name) = source.child(at, Kind::Ident)
                && limit.is_broken(source.text(name))
            {
                let text = source.text(name);
                let message = format!("The name `{text}` has too many capital letters in a row");
                found.node(source, name, message);
            }
        }
    })
}

impl Ignored {
    fn has(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        match source.kind(at) {
            Kind::VariableDef => {
                let is_static = source.has_modifier(at, Kind::LiteralStatic);
                let is_final = source.has_modifier(at, Kind::Final);
                if (is_static && is_final) || (is_field(source, at) && in_interface(source, at)) {
                    self.constants
                } else {
                    (is_static && self.static_ones) || (is_final && self.final_ones)
                }
            }
            Kind::MethodDef => self.overridden && has_annotation(source, at, "Override"),
            _ => false,
        }
    }
}

impl Limit {
    fn is_broken(&self, name: &str) -> bool {
        let mut start = None;
        for (at, c) in name.char_indices() {
            if c.is_uppercase() && c.len_utf16() == 1 {
                start = start.or(Some(at));
                continue;
            }
            if let Some(start) = start.take() {
                let run = span(name, start, at);
                let word = if c == '_' {
                    run
                } else {
                    let mut chars = run.chars();
                    _ = chars.next_back();
                    chars.as_str()
                };
                if self.is_wrong(run, word) {
                    return true;
                }
            }
        }
        start.is_some_and(|start| {
            let run = span(name, start, name.len());
            self.is_wrong(run, run)
        })
    }

    fn is_wrong(&self, run: &str, word: &str) -> bool {
        run.chars().count() > self.capitals && !self.known.iter().any(|known| known == word)
    }
}
