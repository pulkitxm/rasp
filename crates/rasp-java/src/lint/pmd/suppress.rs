use super::report::{Span, end_place, place};
use super::typing::is_exactly;
use super::{File, Violation, literal, tree};
use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use std::collections::BTreeSet;

mod unnecessary;

const MARKER: &str = "NOPMD";
const ANNOTATION: &str = "SuppressWarnings";
const UNUSED: [&str; 6] = [
    "UnusedPrivateField",
    "UnusedLocalVariable",
    "UnusedPrivateMethod",
    "UnusedFormalParameter",
    "UnusedAssignment",
    "SingularField",
];

const SERIAL: [&str; 3] = [
    "BeanMembersShouldSerialize",
    "NonSerializableClass",
    "MissingSerialVersionUID",
];

type Place = (u32, u32);

struct Part {
    value: Id,
    warning: String,
}

type Parts = Vec<Part>;

struct Region {
    start: Place,
    end: Place,
    annotations: Vec<Parts>,
}

#[derive(Default)]
struct Used {
    lines: BTreeSet<u32>,
    parts: BTreeSet<Id>,
}

pub(super) fn filter(file: &File<'_>, found: &mut Vec<Violation>) {
    let wanted = found
        .iter()
        .position(|violation| violation.rule == unnecessary::RULE)
        .map(|at| found.remove(at));
    let used = hide(file, found);
    if let Some(wanted) = wanted {
        unnecessary::report_unused(file, &used, wanted.priority, found);
    }
}

fn hide(file: &File<'_>, found: &mut Vec<Violation>) -> Used {
    let mut used = Used::default();
    if found.is_empty() {
        return used;
    }
    let lines = if file.source.contains(MARKER) {
        marked(file)
    } else {
        BTreeSet::new()
    };
    let (regions, unit) = if file.source.contains(ANNOTATION) {
        regions(file)
    } else {
        (Vec::new(), Vec::new())
    };
    if lines.is_empty() && regions.is_empty() {
        return used;
    }
    let tops = top_level(file);
    found.retain(|violation| {
        let at = violation.start;
        let is_outside = violation.rule == "DanglingJavadoc"
            && !tops.iter().any(|(start, end)| *start <= at && at < *end);
        let part = if is_outside {
            suppressing(&unit, violation.rule)
        } else {
            let last = regions.partition_point(|region| region.start <= at);
            let before = regions.get(..last).unwrap_or_default().iter().rev();
            before
                .filter(|region| at < region.end)
                .find_map(|region| suppressing(&region.annotations, violation.rule))
        };
        if let Some(part) = part {
            used.parts.insert(part);
        } else if lines.contains(&at.0) {
            used.lines.insert(at.0);
        } else {
            return true;
        }
        false
    });
    used
}

fn suppressing(annotations: &[Parts], rule: &str) -> Option<Id> {
    annotations.iter().find_map(|parts| {
        let covering = parts.iter().filter(|part| covers(&part.warning, rule));
        let mut covering: Vec<&Part> = covering.collect();
        covering.sort_by_key(|part| specificity(&part.warning));
        if covering.iter().all(|part| is_own(&part.warning)) {
            covering.last().map(|part| part.value)
        } else {
            covering.first().map(|part| part.value)
        }
    })
}

fn is_own(warning: &str) -> bool {
    warning == "PMD" || warning.starts_with("PMD.")
}

fn specificity(warning: &str) -> u8 {
    match warning {
        "all" => 0,
        "PMD" => 2,
        _ if is_own(warning) => 3,
        _ => 1,
    }
}

fn marked(file: &File<'_>) -> BTreeSet<u32> {
    markers(file).map(|(start, _)| file.line(start)).collect()
}

fn markers<'f>(file: &'f File<'_>) -> impl Iterator<Item = Span> + 'f {
    let comments = file.lexed.comments.iter();
    let spans = comments.map(|comment| (comment.start, comment.end));
    spans.filter(|(start, end)| {
        let text = file.text(*start, *end);
        text.starts_with("//") && text.contains(MARKER)
    })
}

fn covers(warning: &str, rule: &str) -> bool {
    match warning {
        "PMD" | "all" => true,
        "unused" => UNUSED.contains(&rule),
        "serial" => SERIAL.contains(&rule),
        _ => warning.strip_prefix("PMD.") == Some(rule),
    }
}

fn top_level(file: &File<'_>) -> Vec<(Place, Place)> {
    let mut all = Vec::new();
    file.data(file.root).children(&mut |child| {
        let (start, end) = tree::span(file, child);
        all.push((place(file, start), end_place(file, end)));
    });
    all
}

fn regions(file: &File<'_>) -> (Vec<Region>, Vec<Parts>) {
    let mut regions = Vec::new();
    let mut unit = Vec::new();
    let mut before = 0;
    for (id, node) in file.nodes() {
        let (listed, is_top): (&[Id], bool) = match &node.data {
            Data::Package { annotations, .. } | Data::Module { annotations, .. } => {
                (annotations, true)
            }
            Data::Class(_) => (declared(file, id), tree::is_top_level(file, id)),
            Data::Method(_) | Data::Variable(_) => (declared(file, id), false),
            _ => continue,
        };
        let annotations = suppressions(file, listed);
        let mut start = node.start;
        if is_top {
            start = before;
            before = node.end;
        }
        if annotations.is_empty() {
            continue;
        }
        if is_top {
            unit.extend(suppressions(file, listed));
        }
        regions.push(Region {
            start: place(file, start),
            end: end_place(file, node.end),
            annotations,
        });
    }
    regions.sort_by_key(|region| region.start);
    (regions, unit)
}

fn declared<'f>(file: &'f File<'_>, id: Id) -> &'f [Id] {
    tree::modifiers(file, id).map_or(&[], |modifiers| tree::annotations(file, modifiers))
}

fn suppressions(file: &File<'_>, annotations: &[Id]) -> Vec<Parts> {
    let parts = annotations.iter().map(|id| parts(file, *id));
    parts.filter(|parts| !parts.is_empty()).collect()
}

fn parts(file: &File<'_>, annotation: Id) -> Parts {
    let mut found = Vec::new();
    let Data::Annotation { ty, args, .. } = file.data(annotation) else {
        return found;
    };
    if !is_exactly(file, *ty, "java.lang.SuppressWarnings") {
        return found;
    }
    let mut add = |value: Id| {
        found.extend(constant(file, value).map(|warning| Part { value, warning }));
    };
    for arg in args {
        let value = match file.data(*arg) {
            Data::Assignment { target, value } => {
                let is_value =
                    matches!(file.data(*target), Data::Identifier { name } if *name == "value");
                if !is_value {
                    continue;
                }
                *value
            }
            _ => *arg,
        };
        match tree::stripped(file, value) {
            Data::NewArray {
                initializers: Some(values),
                ..
            } => values.iter().copied().for_each(&mut add),
            _ => add(value),
        }
    }
    found
}

fn constant(file: &File<'_>, id: Id) -> Option<String> {
    let id = tree::strip(file, id);
    match file.data(id) {
        Data::Literal {
            kind: LiteralKind::String | LiteralKind::TextBlock,
        } => {
            let (start, end) = tree::span(file, id);
            Some(literal::string(file.text(start, end)))
        }
        Data::Binary { .. } => {
            let mut parts = Vec::new();
            let mut left = id;
            while let Data::Binary {
                op: BinaryOp::Plus,
                left: next,
                right,
            } = file.data(left)
            {
                parts.push(*right);
                left = tree::strip(file, *next);
            }
            if left == id {
                return None;
            }
            parts.push(left);
            let mut text = String::new();
            for part in parts.into_iter().rev() {
                text.push_str(&constant(file, part)?);
            }
            Some(text)
        }
        _ => None,
    }
}
