use super::{annotations, raw_column, type_anchor};
use crate::ast::{ClassKind, Data, Id};
use crate::lint::{File, Finding};
use crate::token::{Token, TokenKind};

const ORDER: [&str; 14] = [
    "public",
    "protected",
    "private",
    "abstract",
    "default",
    "static",
    "sealed",
    "non",
    "final",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

enum Part {
    Annotation(u32),
    Word(u32, usize),
}

#[expect(
    clippy::suspicious_operation_groupings,
    reason = "the operands are meant to differ"
)]
fn parts(file: &File<'_>, modifiers: Id) -> Vec<Part> {
    let node = &file.ast[modifiers];
    let mut annotations = annotations(file, modifiers).iter().peekable();
    let mut parts = Vec::new();
    let mut skip = 0;
    for token in file.tokens(node.start, node.end) {
        if token.start < skip {
            continue;
        }
        if let Some(id) = annotations.next_if(|id| file.ast[**id].start == token.start) {
            skip = file.ast[*id].end;
            parts.push(Part::Annotation(token.start));
            continue;
        }
        let text = file.token_text(*token);
        let is_hyphenated = file.previous(token.start).is_some_and(|before| {
            before.start >= node.start && before.end == token.start && is_minus(file, before)
        });
        if let Some(rank) = ORDER.iter().position(|word| *word == text)
            && !is_hyphenated
        {
            parts.push(Part::Word(token.start, rank));
        }
    }
    parts
}

fn is_minus(file: &File<'_>, token: Token) -> bool {
    token.kind == TokenKind::Operator && file.token_text(token) == "-"
}

fn owner_kind(file: &File<'_>, id: Id) -> Option<ClassKind> {
    match file.data(file.parent(id)?) {
        Data::Class(class) => Some(class.kind),
        _ => None,
    }
}

fn takes_type_annotations(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Method(method) => {
            let is_void = method.return_type.is_some_and(
                |ty| matches!(file.data(ty), Data::PrimitiveType { name } if *name == "void"),
            );
            !is_void && !method.compact && owner_kind(file, id) != Some(ClassKind::Annotation)
        }
        Data::Variable(_) => !file.parent(id).is_some_and(|parent| {
            matches!(
                file.data(parent),
                Data::Try { .. } | Data::BindingPattern { .. }
            )
        }),
        _ => false,
    }
}

pub(super) fn modifier_order(file: &File<'_>, found: &mut Vec<Finding>) {
    for (id, node) in file.nodes() {
        let modifiers = match &node.data {
            Data::Class(class) => class.modifiers,
            Data::Method(method) => method.modifiers,
            Data::Variable(variable) => variable.modifiers,
            _ => continue,
        };
        let mut highest: Option<usize> = None;
        for part in parts(file, modifiers) {
            match (part, highest) {
                (Part::Annotation(_), None) => {}
                (Part::Annotation(at), Some(_)) => {
                    if !takes_type_annotations(file, id) {
                        let message = "Put the annotations before the modifiers".to_owned();
                        found.push(file.token_finding("ModifierOrder", at, message));
                    }
                    break;
                }
                (Part::Word(at, rank), Some(before)) if rank < before => {
                    let [word, other] =
                        [rank, before].map(|rank| ORDER.get(rank).copied().unwrap_or_default());
                    let message = format!("Put the modifier `{word}` before `{other}`");
                    found.push(file.token_finding("ModifierOrder", at, message));
                    break;
                }
                (Part::Word(_, rank), _) => highest = Some(rank),
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Type,
    Method,
    Field,
}

impl Place {
    const fn rule(self) -> &'static str {
        match self {
            Self::Type => "AnnotationLocationTypeAndPackageAndMembers",
            Self::Method => "AnnotationLocationMethodsAndCtors",
            Self::Field => "AnnotationLocationVariables",
        }
    }
}

fn has_value(file: &File<'_>, id: Id) -> bool {
    let Data::Annotation { args, .. } = file.data(id) else {
        return false;
    };
    args.iter().any(|arg| match file.data(*arg) {
        Data::Annotation { .. } => false,
        Data::NewArray { ty, .. } => ty.is_some(),
        _ => true,
    })
}

fn check_locations(
    file: &File<'_>,
    place: Place,
    annotations: &[Id],
    anchor: u32,
    found: &mut Vec<Finding>,
) {
    let Some(first) = annotations.first() else {
        return;
    };
    let indent = raw_column(file, file.ast[*first].start);
    let mut line_before = None;
    for (index, id) in annotations.iter().enumerate() {
        let start = file.ast[*id].start;
        let line = file.line(start);
        let next = annotations
            .get(index + 1)
            .map_or(anchor, |next| file.ast[*next].start);
        let after_other = line_before == Some(line);
        let before_other = file.line(next) == line;
        line_before = Some(line);
        let shares_line = match place {
            Place::Type => after_other || before_other,
            Place::Method => after_other || (before_other && has_value(file, *id)),
            Place::Field => false,
        };
        let message = if shares_line {
            "Put the annotation on its own line"
        } else if !after_other && raw_column(file, start) != indent {
            "Indent the annotation like the first one"
        } else {
            continue;
        };
        found.push(file.token_finding(place.rule(), start, message.to_owned()));
    }
}

pub(super) fn annotation_location(file: &File<'_>, found: &mut Vec<Finding>) {
    let types = file.nodes().filter_map(|(_, node)| match &node.data {
        Data::Class(class) => Some(class),
        _ => None,
    });
    for class in types {
        for id in &class.members {
            if let Data::Variable(variable) = file.data(*id) {
                let place = if variable.enum_constant {
                    Place::Type
                } else {
                    Place::Field
                };
                check_modifiers(file, *id, place, variable.modifiers, found);
            }
        }
    }
    for (id, node) in file.nodes() {
        let (place, modifiers) = match &node.data {
            Data::Package { annotations, .. } | Data::Module { annotations, .. } => {
                let last = annotations
                    .last()
                    .map_or(node.start, |id| file.ast[*id].end);
                let anchor = file.next(last).map_or(last, |token| token.start);
                check_locations(file, Place::Type, annotations, anchor, found);
                continue;
            }
            Data::Class(class) => (Place::Type, class.modifiers),
            Data::Method(method) if owner_kind(file, id) == Some(ClassKind::Annotation) => {
                (Place::Type, method.modifiers)
            }
            Data::Method(method) => (Place::Method, method.modifiers),
            _ => continue,
        };
        check_modifiers(file, id, place, modifiers, found);
    }
}

fn check_modifiers(file: &File<'_>, id: Id, place: Place, modifiers: Id, found: &mut Vec<Finding>) {
    let all = annotations(file, modifiers);
    let keyword = parts(file, modifiers)
        .into_iter()
        .find_map(|part| match part {
            Part::Word(at, _) => Some(at),
            Part::Annotation(_) => None,
        });
    let leading = keyword.map_or(all.len(), |at| {
        all.partition_point(|id| file.ast[*id].start < at)
    });
    let leading = all.get(..leading).unwrap_or_default();
    let Some(last) = leading.last() else {
        return;
    };
    let last = file.ast[*last].end;
    let anchor = match file.data(id) {
        _ if keyword.is_some() => keyword.unwrap_or(last),
        Data::Method(method) if method.type_params.is_empty() && method.return_type.is_some() => {
            method.return_type.map_or(last, |ty| type_anchor(file, ty))
        }
        _ => file.next(last).map_or(last, |token| token.start),
    };
    check_locations(file, place, leading, anchor, found);
}
