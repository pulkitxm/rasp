use super::shared::{is_negative, unsigned};
use crate::ast::{Data, Id, LiteralKind, UnaryOp};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation, errorprone, literal};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const CARD: Kind = ("DoNotHardCodeSDCard", 3);
const DUPLICATE: Kind = ("AvoidDuplicateLiterals", 3);
const IN_CONDITION: Kind = ("AvoidLiteralsInIfCondition", 3);
const LOWERCASE: Kind = ("LongLiteralEndingWithLowercaseL", 3);

fn text(file: &File<'_>, id: Id) -> String {
    let node = &file.ast[id];
    literal::unicode(file.text(node.start, node.end))
}

pub(super) fn sd_card(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let is_string = matches!(
            node.data,
            Data::Literal {
                kind: LiteralKind::String
            }
        );
        if is_string && text(file, id).starts_with("\"/sdcard") {
            let span = tree::location(file, id);
            report(file, found, CARD, span, "Do not hardcode /sdcard.");
        }
    }
}

pub(super) fn lowercase_long(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let is_long = matches!(
            node.data,
            Data::Literal {
                kind: LiteralKind::Long
            }
        );
        if is_long && file.text(node.start, node.end).ends_with('l') {
            let message = "Use uppercase 'L' to indicate long literals";
            let span = if is_negative(file, id) {
                unsigned(file, id)
            } else {
                tree::location(file, id)
            };
            report(file, found, LOWERCASE, span, message);
        }
    }
}

struct Limits {
    most: usize,
    shortest: usize,
    skips_annotations: bool,
    exceptions: Vec<String>,
}

pub(super) fn duplicates(options: &mut Options<'_>) -> Check {
    let limits = Limits {
        most: positive(options, "maxDuplicateLiterals", 4),
        shortest: positive(options, "minimumLength", 3),
        skips_annotations: options.flag("skipAnnotations", false),
        exceptions: errorprone::list(options, "exceptionList", ""),
    };
    Box::new(move |file, found| duplicate_strings(file, &limits, found))
}

fn positive(options: &mut Options<'_>, name: &'static str, default: usize) -> usize {
    let value = options.number(name, default);
    if value == 0 {
        options.refuse(name);
    }
    value
}

fn duplicate_strings(file: &File<'_>, limits: &Limits, found: &mut Vec<Violation>) {
    let mut seen: BTreeMap<String, (Id, usize)> = BTreeMap::new();
    let mut annotated = vec![false; file.ast.len()];
    for (id, node) in file.nodes() {
        let is_annotated = matches!(node.data, Data::Annotation { .. })
            || file.parent(id).is_some_and(|above| {
                annotated
                    .get(above.0 as usize)
                    .is_some_and(|is_annotated| *is_annotated)
            });
        if let Some(slot) = annotated.get_mut(id.0 as usize) {
            *slot = is_annotated;
        }
        let Data::Literal {
            kind: LiteralKind::String | LiteralKind::TextBlock,
        } = node.data
        else {
            continue;
        };
        if limits.skips_annotations && is_annotated {
            continue;
        }
        let text = text(file, id);
        let inner = text.get(1..text.len().saturating_sub(1));
        let is_ignored = inner.is_some_and(|inner| {
            inner.chars().map(char::len_utf16).sum::<usize>() < limits.shortest
                || limits.exceptions.iter().any(|exception| exception == inner)
        });
        if is_ignored {
            continue;
        }
        let (first, count) = seen.entry(text).or_insert((id, 0));
        if node.start < file.ast[*first].start {
            *first = id;
        }
        *count += 1;
    }
    for (text, (first, count)) in seen {
        if count >= limits.most {
            let span = tree::location(file, first);
            let line = grouped(&file.line(span.0).to_string());
            let count = grouped(&count.to_string());
            let printed = printable(&literal::string(&text));
            let message = format!(
                "The String literal \"{printed}\" appears {count} times in this file; the first occurrence is on line {line}"
            );
            report(file, found, DUPLICATE, span, message);
        }
    }
}

fn grouped(digits: &str) -> String {
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn printable(text: &str) -> String {
    let mut out = String::new();
    for unit in text.encode_utf16() {
        match unit {
            0 => {}
            0x08 => out.push_str("\\b"),
            0x09 => out.push_str("\\t"),
            0x0a => out.push_str("\\n"),
            0x0c => out.push_str("\\f"),
            0x0d => out.push_str("\\r"),
            0x22 => out.push_str("\\\""),
            0x27 => out.push_str("\\'"),
            0x5c => out.push_str("\\\\"),
            0x20..=0x7e => out.extend(char::from_u32(u32::from(unit))),
            _ => _ = write!(out, "\\u{unit:04x}"),
        }
    }
    out
}

pub(super) fn in_conditions(options: &mut Options<'_>) -> Check {
    let ignored = options.words("ignoreMagicNumbers", "-1,0");
    let is_shallow = options.flag("ignoreExpressions", true);
    Box::new(move |file, found| conditions(file, &ignored, is_shallow, found))
}

#[derive(Clone, Copy, Default)]
struct Place {
    is_condition: bool,
    is_inside: bool,
}

fn conditions(file: &File<'_>, ignored: &[String], is_shallow: bool, found: &mut Vec<Violation>) {
    let mut places = vec![Place::default(); file.ast.len()];
    let mut counts: BTreeMap<Id, usize> = BTreeMap::new();
    for (id, node) in file.nodes() {
        let Some(above) = file.parent(id) else {
            continue;
        };
        let outer = lookup(&places, above);
        let is_wrapped = matches!(file.data(above), Data::Parenthesized { .. });
        let is_header = matches!(file.data(above), Data::If { condition, .. } if *condition == id);
        let place = Place {
            is_condition: is_header || outer.is_condition && is_wrapped,
            is_inside: outer.is_inside || outer.is_condition && !is_wrapped,
        };
        if let Some(slot) = places.get_mut(id.0 as usize) {
            *slot = place;
        }
        let is_counted = matches!(node.data, Data::Literal { kind }
            if !matches!(kind, LiteralKind::Null | LiteralKind::Boolean));
        if !is_counted || !place.is_inside {
            continue;
        }
        let is_folded = is_negative(file, id);
        let Some((owner, is_direct)) = owner(file, id) else {
            continue;
        };
        let around = lookup(&places, owner);
        let is_simple = is_direct && around.is_condition && !is_folded;
        if is_simple && !is_shallow {
            *counts.entry(owner).or_default() += 1;
        }
        let span = unsigned(file, id);
        let text = literal::unicode(file.text(span.0, span.1));
        let is_reported = |text: &str| !ignored.iter().any(|ignored| ignored == text);
        let is_nested = is_folded || around.is_inside || !is_direct && around.is_condition;
        let has_minus = is_folded
            || is_direct
                && matches!(
                    file.data(owner),
                    Data::Unary {
                        op: UnaryOp::Minus,
                        ..
                    }
                );
        let is_deep = || {
            if has_minus {
                is_reported(&format!("-{text}"))
            } else {
                is_reported(&text)
            }
        };
        if is_simple && is_reported(&text) || !is_shallow && is_nested && is_deep() {
            let message = message(&text);
            let span = if is_folded {
                span
            } else {
                tree::location(file, id)
            };
            report(file, found, IN_CONDITION, span, message);
        }
    }
    for (condition, _) in counts.into_iter().filter(|(_, count)| *count > 1) {
        let span = tree::location(file, condition);
        let name = tree::called(file, condition).map_or("null", |(_, name, _)| name);
        report(file, found, IN_CONDITION, span, message(name));
    }
}

fn message(value: &str) -> String {
    format!("Avoid using literals such as {value} in if statements")
}

fn lookup(places: &[Place], id: Id) -> Place {
    places.get(id.0 as usize).copied().unwrap_or_default()
}

fn owner(file: &File<'_>, id: Id) -> Option<(Id, bool)> {
    let above = tree::parent(file, id)?;
    match file.data(above) {
        Data::MemberSelect { .. } => {
            let call = file.parent(above)?;
            let is_call = matches!(file.data(call), Data::MethodInvocation { select, .. }
                if *select == above);
            Some((if is_call { call } else { above }, true))
        }
        Data::MethodInvocation { .. } | Data::NewClass { .. } | Data::NewArray { .. } => {
            Some((above, false))
        }
        _ => Some((above, true)),
    }
}
