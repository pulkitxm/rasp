use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::scope::{has_annotation, in_interface, is_field};
use crate::lint::checkstyle::tree::{Kind, Ref};

const DEFAULT: [Kind; 11] = [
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
];

#[derive(Clone, Copy)]
struct Ignored {
    finals: bool,
    statics: bool,
    static_finals: bool,
    overridden_methods: bool,
}

pub(super) fn build(options: &mut Options<'_>) -> Check {
    let tokens = options.tokens(&DEFAULT, &[Kind::EnumConstantDef]);
    let length = options.number("allowedAbbreviationLength", 3);
    let allowed = options.words("allowedAbbreviations", "");
    let ignored = Ignored {
        finals: options.flag("ignoreFinal", true),
        statics: options.flag("ignoreStatic", true),
        static_finals: options.flag("ignoreStaticFinal", true),
        overridden_methods: options.flag("ignoreOverriddenMethods", true),
    };
    let longest = length.saturating_add(1);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !tokens.has(source.kind(at)) || is_ignored(source, at, ignored) {
                continue;
            }
            let Some(name) = source.child(at, Kind::Ident) else {
                continue;
            };
            let text = source.text(name);
            if has_long_abbreviation(text, longest, &allowed) {
                let message = format!(
                    "Abbreviation in name '{text}' must contain no more than '{longest}' \
                     consecutive capital letters."
                );
                found.node(source, name, message);
            }
        }
    })
}

fn is_ignored(source: &Source<'_, '_>, at: Ref, ignored: Ignored) -> bool {
    match source.kind(at) {
        Kind::VariableDef => {
            let is_static = source.has_modifier(at, Kind::LiteralStatic);
            let is_final = source.has_modifier(at, Kind::Final);
            let is_constant =
                (is_static && is_final) || (is_field(source, at) && in_interface(source, at));
            if is_constant {
                ignored.static_finals
            } else {
                (ignored.finals && is_final) || (ignored.statics && is_static)
            }
        }
        Kind::MethodDef => ignored.overridden_methods && has_annotation(source, at, "Override"),
        _ => false,
    }
}

const fn is_capital(letter: char) -> bool {
    letter.len_utf16() == 1 && letter.is_uppercase()
}

fn has_long_abbreviation(name: &str, longest: usize, allowed: &[String]) -> bool {
    let letters: Vec<char> = name.chars().collect();
    let mut runs = letters
        .chunk_by(|a, b| is_capital(*a) == is_capital(*b))
        .peekable();
    while let Some(run) = runs.next() {
        if run.len() <= longest || !run.first().is_some_and(|first| is_capital(*first)) {
            continue;
        }
        let ends_word = runs
            .peek()
            .and_then(|next| next.first())
            .is_none_or(|next| *next == '_');
        let abbreviation: String = run
            .iter()
            .take(run.len() - usize::from(!ends_word))
            .collect();
        if !allowed.contains(&abbreviation) {
            return true;
        }
    }
    false
}
