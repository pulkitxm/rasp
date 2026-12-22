use super::report::{end_place, place};
use super::typing::is_exactly;
use super::{File, Violation, comments, literal, tree};
use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use std::collections::BTreeSet;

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

const ANCHORED: [&str; 3] = ["CommentContent", "CommentSize", "ExcessiveImports"];
const SERIAL: [&str; 3] = [
    "BeanMembersShouldSerialize",
    "NonSerializableClass",
    "MissingSerialVersionUID",
];

type Place = (u32, u32);

struct Region {
    start: Place,
    end: Place,
    warnings: Vec<String>,
}

pub(super) fn filter(file: &File<'_>, found: &mut Vec<Violation>) {
    if found.is_empty() {
        return;
    }
    if file.source.contains(MARKER) {
        let lines = marked(file);
        found.retain(|violation| !lines.contains(&violation.start.0));
    }
    if !file.source.contains(ANNOTATION) {
        return;
    }
    let (regions, unit) = regions(file);
    if regions.is_empty() {
        return;
    }
    let tops = top_level(file);
    found.retain(|violation| {
        let at = violation.start;
        if ANCHORED.contains(&violation.rule) {
            return true;
        }
        if violation.rule == "DanglingJavadoc"
            && !tops.iter().any(|(start, end)| *start <= at && at < *end)
        {
            return !unit.iter().any(|warning| covers(warning, violation.rule));
        }
        let last = regions.partition_point(|region| region.start <= at);
        !regions.iter().take(last).any(|region| {
            at < region.end
                && region
                    .warnings
                    .iter()
                    .any(|warning| covers(warning, violation.rule))
        })
    });
}

#[derive(Debug, Default)]
pub struct Anchors {
    regions: Vec<(u32, u32, Vec<String>)>,
    unit: Vec<String>,
    tops: Vec<(u32, u32)>,
}

impl Anchors {
    pub fn new(file: &File<'_>) -> Self {
        let mut anchors = Self::default();
        if !file.source.contains(ANNOTATION) {
            return anchors;
        }
        let docs = comments::javadocs(file);
        let start_of = |id: Id| {
            let start = file.ast[id].start;
            let doc = comments::owned_index(file, &docs, start).and_then(|index| docs.get(index));
            doc.map_or(start, |doc| doc.start)
        };
        file.data(file.root)
            .children(&mut |child| anchors.tops.push((start_of(child), file.ast[child].end)));
        let mut before = 0;
        for (id, is_top, warnings) in declarations(file) {
            let end = file.ast[id].end;
            let start = if is_top { before } else { start_of(id) };
            if is_top {
                before = end;
                anchors.unit.extend(warnings.iter().cloned());
            }
            if !warnings.is_empty() {
                anchors.regions.push((start, end, warnings));
            }
        }
        anchors
    }

    pub fn hides_unit(&self, rule: &str) -> bool {
        self.unit.iter().any(|warning| covers(warning, rule))
    }

    pub fn hides(&self, rule: &str, at: u32) -> bool {
        let holds = |start: u32, end: u32| start <= at && at < end;
        if !self.tops.iter().any(|(start, end)| holds(*start, *end)) {
            return self.hides_unit(rule);
        }
        self.regions.iter().any(|(start, end, warnings)| {
            holds(*start, *end) && warnings.iter().any(|warning| covers(warning, rule))
        })
    }
}

fn marked(file: &File<'_>) -> BTreeSet<u32> {
    let comments = file.lexed.comments.iter();
    comments
        .filter(|comment| {
            let text = file.text(comment.start, comment.end);
            text.starts_with("//") && text.contains(MARKER)
        })
        .map(|comment| file.line(comment.start))
        .collect()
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

fn declarations(file: &File<'_>) -> Vec<(Id, bool, Vec<String>)> {
    let mut found = Vec::new();
    for (id, node) in file.nodes() {
        let (annotations, is_top): (&[Id], bool) = match &node.data {
            Data::Package { annotations, .. } | Data::Module { annotations, .. } => {
                (annotations, true)
            }
            Data::Class(_) => (declared(file, id), tree::is_top_level(file, id)),
            Data::Method(_) | Data::Variable(_) => (declared(file, id), false),
            _ => continue,
        };
        let warnings = warnings(file, annotations);
        if is_top || !warnings.is_empty() {
            found.push((id, is_top, warnings));
        }
    }
    found
}

fn regions(file: &File<'_>) -> (Vec<Region>, Vec<String>) {
    let mut regions = Vec::new();
    let mut unit = Vec::new();
    let mut before = 0;
    for (id, is_top, warnings) in declarations(file) {
        let node = &file.ast[id];
        let mut start = node.start;
        if is_top {
            start = before;
            before = node.end;
        }
        if warnings.is_empty() {
            continue;
        }
        if is_top {
            unit.extend(warnings.iter().cloned());
        }
        regions.push(Region {
            start: place(file, start),
            end: end_place(file, node.end),
            warnings,
        });
    }
    regions.sort_by_key(|region| region.start);
    (regions, unit)
}

fn declared<'f>(file: &'f File<'_>, id: Id) -> &'f [Id] {
    tree::modifiers(file, id).map_or(&[], |modifiers| tree::annotations(file, modifiers))
}

fn warnings(file: &File<'_>, annotations: &[Id]) -> Vec<String> {
    let mut found = Vec::new();
    for annotation in annotations {
        let Data::Annotation { ty, args, .. } = file.data(*annotation) else {
            continue;
        };
        if !is_exactly(file, *ty, "java.lang.SuppressWarnings") {
            continue;
        }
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
                } => found.extend(values.iter().filter_map(|value| constant(file, *value))),
                _ => found.extend(constant(file, value)),
            }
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
