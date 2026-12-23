use std::collections::{BTreeMap, BTreeSet};

use super::super::performance::support::{argument_of, number, receiver};
use crate::ast::{Data, Id, LiteralKind};
use crate::lint::pmd::expressions::{accessed, constructor_call, field_access, variable_access};
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{Constant, Variable, access};
use crate::lint::pmd::typing::{is_exactly, is_same_variable};
use crate::lint::pmd::{File, Violation};

const KEY: Kind = ("HardCodedCryptoKey", 3);
const VECTOR: Kind = ("InsecureCryptoIv", 3);

pub(super) fn hard_coded_keys(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Do not use hard coded encryption keys";
    check(file, "javax.crypto.spec.SecretKeySpec", KEY, message, found);
}

pub(super) fn hard_coded_vectors(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Do not use hard coded initialization vector in crypto operations";
    check(
        file,
        "javax.crypto.spec.IvParameterSpec",
        VECTOR,
        message,
        found,
    );
}

fn check(file: &File<'_>, ty: &str, rule: Kind, message: &str, found: &mut Vec<Violation>) {
    let mut search = Search {
        file,
        seen: BTreeSet::new(),
        histories: BTreeMap::new(),
        spans: Vec::new(),
    };
    for (id, node) in file.nodes() {
        let Some((_, [first, ..])) = constructor_call(file, id) else {
            continue;
        };
        if !is_exactly(file, id, ty) {
            continue;
        }
        let is_extended = matches!(node.data, Data::NewClass { body: Some(body), .. }
        if tree::class(file, body).is_some_and(|class| {
            !class.members.is_empty()
                || !tree::empty_declarations(file, body, class).is_empty()
        }));
        if !is_extended {
            search.value(tree::strip(file, *first));
        }
    }
    for span in search.spans {
        report(file, found, rule, span, message);
    }
}

struct History {
    places: BTreeMap<Id, usize>,
    changed: Option<usize>,
    assigned: Vec<(usize, Id)>,
    taken: usize,
}

impl History {
    fn new(file: &File<'_>, declaration: Id, usage: Id) -> Self {
        let all = file.types().usages(declaration);
        let is_bytes = is_exactly(file, declaration, "byte[]");
        let assigned = all.iter().enumerate().filter_map(|(place, other)| {
            let (target, value) = assignment_around(file, *other)?;
            (target == *other).then_some((place, value))
        });
        Self {
            places: all.iter().copied().zip(0..).collect(),
            changed: all
                .iter()
                .position(|other| is_bytes && is_changed(file, usage, *other)),
            assigned: assigned.collect(),
            taken: 0,
        }
    }

    fn take(&mut self, usage: Id) -> Option<Vec<Id>> {
        let end = self.places.get(&usage).copied().unwrap_or(usize::MAX);
        if self.changed.is_some_and(|changed| changed < end) {
            return None;
        }
        let rest = self.assigned.get(self.taken..).unwrap_or_default();
        let before = rest.iter().take_while(|(place, _)| *place < end);
        let values: Vec<Id> = before.map(|(_, value)| *value).collect();
        self.taken += values.len();
        Some(values)
    }
}

struct Search<'f, 's> {
    file: &'f File<'s>,
    seen: BTreeSet<Id>,
    histories: BTreeMap<Id, History>,
    spans: Vec<Span>,
}

impl Search<'_, '_> {
    fn value(&mut self, value: Id) {
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            if self.seen.insert(value) {
                self.examine(value, &mut pending);
            }
        }
    }

    fn examine(&mut self, value: Id, pending: &mut Vec<Id>) {
        let file = self.file;
        if let Some(variable) = named_variable(file, value)
            && file.types().reference(variable).is_some()
        {
            self.variable(variable, pending);
            return;
        }
        match file.data(value) {
            Data::NewArray {
                ty: Some(_),
                initializers: Some(_),
                ..
            } => self.spans.push(braces(file, value)),
            Data::NewArray {
                ty: Some(_),
                dimensions,
                ..
            } => {
                let length = dimensions.first().and_then(|size| number(file, *size));
                if length.is_none_or(|length| length > 0) {
                    self.spans.push(tree::location(file, value));
                }
            }
            Data::NewArray { .. } => self.spans.push(tree::span(file, value)),
            _ => match decoded_characters(file, value) {
                Some(characters) => self.characters(characters),
                None => self.literal(value),
            },
        }
    }

    fn variable(&mut self, usage: Id, pending: &mut Vec<Id>) {
        let file = self.file;
        let types = file.types();
        let Some(declaration) = types.declaration(usage) else {
            let is_text = types.constant(usage).is_some_and(|folded| {
                folded.is_constant && matches!(folded.value, Constant::Text(_))
            });
            if is_text {
                self.spans.push(tree::location(file, usage));
            }
            return;
        };
        let history = self
            .histories
            .entry(declaration)
            .or_insert_with(|| History::new(file, declaration, usage));
        let Some(assigned) = history.take(usage) else {
            return;
        };
        let variable = tree::variable(file, declaration);
        let init = variable
            .filter(|variable| !variable.enum_constant)
            .and_then(|variable| variable.init);
        pending.extend(init.map(|init| tree::strip(file, init)));
        pending.extend(assigned);
    }

    fn characters(&mut self, characters: Id) {
        let file = self.file;
        let mut value = characters;
        let mut seen = BTreeSet::new();
        while seen.insert(value) && variable_access(file, value).is_some() {
            let declaration = file.types().declaration(value);
            let init = declaration
                .and_then(|declaration| tree::variable(file, declaration))
                .and_then(|variable| variable.init);
            let Some(init) = init else {
                return;
            };
            value = tree::strip(file, init);
        }
        if let Data::NewArray {
            initializers: Some(items),
            ..
        } = file.data(value)
            && items.iter().all(|item| {
                file.types().constant(*item).is_some_and(|folded| {
                    folded.is_constant && matches!(folded.value, Constant::Char(_))
                })
            })
        {
            self.spans.push(braces(file, value));
        }
    }

    fn literal(&mut self, value: Id) {
        let file = self.file;
        let mut literal = None;
        file.ast.walk(value, &mut |id, above| {
            let is_text = matches!(
                file.data(id),
                Data::Literal {
                    kind: LiteralKind::String | LiteralKind::TextBlock
                }
            );
            if literal.is_none() && is_text && !is_property_name(file, id) {
                literal = Some(id);
            }
            literal.is_none() && (above.is_none() || !tree::is_boundary(file, id))
        });
        let span = literal.map(|literal| tree::location(file, literal));
        self.spans.extend(span);
    }
}

fn named_variable(file: &File<'_>, value: Id) -> Option<Id> {
    let named = match file.data(value) {
        Data::MethodInvocation { .. } => receiver(file, value)?,
        _ => value,
    };
    variable_access(file, named).map(|_| named)
}

fn decoded_characters(file: &File<'_>, value: Id) -> Option<Id> {
    let (ty, [only]) = constructor_call(file, value)? else {
        return None;
    };
    let only = tree::strip(file, *only);
    (is_exactly(file, ty, "java.lang.String") && is_exactly(file, only, "char[]")).then_some(only)
}

fn braces(file: &File<'_>, array: Id) -> Span {
    let (start, end) = tree::span(file, array);
    let from = match file.data(array) {
        Data::NewArray { ty: Some(ty), .. } => file.ast[*ty].end,
        _ => return (start, end),
    };
    let open = file
        .tokens(from, end)
        .iter()
        .find(|token| token.kind == crate::token::TokenKind::LeftBrace);
    (open.map_or(start, |open| open.start), end)
}

fn assignment_around(file: &File<'_>, id: Id) -> Option<(Id, Id)> {
    match tree::parent_data(file, id)? {
        Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. } => {
            Some((tree::strip(file, *target), tree::strip(file, *value)))
        }
        _ => None,
    }
}

fn is_changed(file: &File<'_>, usage: Id, other: Id) -> bool {
    if is_argument(file, other) {
        return true;
    }
    if let Some((target, value)) = assignment_around(file, other) {
        return is_own_field(file, target) && is_same_variable(file, usage, value)
            || is_same_variable(file, usage, target) && accessed(file, value).is_some();
    }
    let Some(element) = tree::parent(file, other)
        .filter(|above| matches!(file.data(*above), Data::ArrayAccess { .. }))
    else {
        return false;
    };
    assignment_around(file, element).is_some_and(|(target, value)| {
        target == element
            && (matches!(file.data(value), Data::MethodInvocation { .. })
                || constructor_call(file, value).is_some())
    })
}

fn is_argument(file: &File<'_>, id: Id) -> bool {
    argument_of(file, id).is_some()
}

fn is_own_field(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    let Some(Variable::Field { field, .. }) = types.reference(id) else {
        return false;
    };
    let field = types.field(field);
    if variable_access(file, id).is_some() {
        return field.flags & access::STATIC == 0;
    }
    field_access(file, id).is_some()
        && tree::enclosing_class(file, id).and_then(|class| types.declared_class(class))
            == Some(field.owner)
}

fn is_property_name(file: &File<'_>, literal: Id) -> bool {
    let call = file
        .ancestors(literal)
        .find(|above| tree::called(file, *above).is_some());
    let Some(call) = call else {
        return false;
    };
    let Some((_, "getProperty", [first, ..])) = tree::called(file, call) else {
        return false;
    };
    let is_name = std::iter::once(literal)
        .chain(file.ancestors(literal))
        .take_while(|id| *id == literal || !tree::is_boundary(file, *id))
        .any(|id| id == *first);
    is_name
        && file
            .types()
            .matches(call, "java.lang.System#getProperty(_*)")
}
