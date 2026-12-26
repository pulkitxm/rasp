mod implied;
mod parameters;
mod redundant;

use super::super::super::tree::{Kind, Ref};
use super::super::options::Options;
use super::super::source::Source;
use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("ClassMemberImpliedModifier", implied::implied_in_classes),
    (
        "InterfaceMemberImpliedModifier",
        implied::implied_in_interfaces,
    ),
    ("FinalParameters", parameters::final_parameters),
    ("ModifierOrder", modifier_order),
    ("RedundantModifier", redundant::redundant_modifier),
];

const ORDER: [&str; 14] = [
    "public",
    "protected",
    "private",
    "abstract",
    "default",
    "static",
    "sealed",
    "non-sealed",
    "final",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

fn modifier_order(options: &mut Options<'_>) -> Check {
    let mut order = options.words("modifiersOrder", "");
    let count = order.len();
    let is_known = order.iter().all(|word| ORDER.contains(&word.as_str()));
    for word in ORDER {
        if !order.iter().any(|known| known == word) {
            order.push(word.to_owned());
        }
    }
    if !is_known || order.len() != ORDER.len() || count > ORDER.len() {
        options.refuse("modifiersOrder");
    }
    Box::new(move |source, found| {
        for modifiers in source.all(Kind::Modifiers) {
            let mut highest: Option<usize> = None;
            for at in source.children(modifiers) {
                if source.kind(at) == Kind::Annotation {
                    if highest.is_none() {
                        continue;
                    }
                    if !takes_type_annotations(source, modifiers) {
                        found.node(source, at, "Put the annotations before the modifiers");
                    }
                    break;
                }
                let rank = order.iter().position(|word| word == source.text(at));
                if rank < highest {
                    let word = source.text(at);
                    found.node(source, at, format!("Put the modifier `{word}` earlier"));
                    break;
                }
                highest = rank;
            }
        }
    })
}

fn takes_type_annotations(source: &Source<'_, '_>, modifiers: Ref) -> bool {
    let Some(owner) = source.parent(modifiers) else {
        return false;
    };
    match source.kind(owner) {
        Kind::MethodDef => {
            let ty = source.child(owner, Kind::Type);
            !ty.is_some_and(|ty| source.has(ty, Kind::LiteralVoid))
        }
        Kind::CtorDef | Kind::VariableDef | Kind::ParameterDef => true,
        _ => false,
    }
}
