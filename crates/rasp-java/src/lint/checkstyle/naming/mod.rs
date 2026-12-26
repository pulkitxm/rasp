mod distance;
mod imports;
mod members;
mod modifiers;
mod names;
mod units;

pub(super) use distance::{Limits, distant_uses};
pub(super) use members::{accessors, constructors, overloads};
pub(super) use names::{method_names, names};
pub(super) use units::{DIRECTIVES, directives};

use super::Rule;
use crate::ast::{Data, Id};
use crate::lint::File;

pub(super) const RULES: &[Rule] = &[
    names::names,
    distance::usage_distance,
    imports::avoided_imports,
    imports::import_order,
    units::types_and_file,
    units::package,
    units::directive_order,
    members::overloads,
    members::constructors,
    members::accessors,
    members::finalizers,
    members::multiple_variables,
    members::array_style,
    modifiers::modifier_order,
    modifiers::annotation_location,
];

const SHORT_MARKER: &str = "Override";
const MARKERS: [&str; 2] = [SHORT_MARKER, "java.lang.Override"];

fn annotations<'f>(file: &'f File<'_>, modifiers: Id) -> &'f [Id] {
    match file.data(modifiers) {
        Data::Modifiers { annotations, .. } => {
            let end = file.ast[modifiers].end;
            let own = annotations.partition_point(|id| file.ast[*id].start < end);
            annotations.get(..own).unwrap_or_default()
        }
        _ => &[],
    }
}

fn is_marked(file: &File<'_>, modifiers: Id, markers: &[&str]) -> bool {
    annotations(file, modifiers).iter().any(|id| {
        let Data::Annotation { ty, .. } = file.data(*id) else {
            return false;
        };
        let node = &file.ast[*ty];
        let tokens = file.tokens(node.start, node.end).iter();
        let name: String = tokens.map(|token| file.token_text(*token)).collect();
        markers.contains(&name.as_str())
    })
}

fn type_anchor(file: &File<'_>, mut ty: Id) -> u32 {
    loop {
        let node = &file.ast[ty];
        ty = match &node.data {
            Data::ArrayType { element: inner }
            | Data::ParameterizedType { ty: inner, .. }
            | Data::AnnotatedType { ty: inner, .. } => *inner,
            Data::MemberSelect { expr, .. } => {
                let dot = file.next(file.ast[*expr].end);
                return dot.map_or(node.start, |token| token.start);
            }
            _ => return node.start,
        };
    }
}

pub(super) fn declared_at(file: &File<'_>, id: Id) -> u32 {
    match file.data(id) {
        Data::Variable(variable) => distance::anchor(file, id, variable),
        _ => method_anchor(file, id),
    }
}

fn method_anchor(file: &File<'_>, id: Id) -> u32 {
    let start = file.ast[id].start;
    match file.data(id) {
        Data::Method(method)
            if method.type_params.is_empty() && file.ast[method.modifiers].start == start =>
        {
            let modifiers = &file.ast[method.modifiers];
            match method.return_type {
                Some(ty) if modifiers.end == start => type_anchor(file, ty),
                _ => start,
            }
        }
        _ => start,
    }
}

fn raw_column(file: &File<'_>, at: u32) -> usize {
    let index = file.line_index(at);
    let start = file.line_start(index);
    if file.is_plain(index) {
        return at as usize - start;
    }
    file.source[start..at as usize].chars().count()
}
