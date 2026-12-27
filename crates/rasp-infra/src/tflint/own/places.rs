use std::collections::HashSet;

use crate::hcl::ast::{Attribute, Block, Expr, ExprKind, Item, Part};
use crate::limit;
use crate::text::Span;
use crate::tflint::Severity;
use crate::tflint::expression::{Reference, Visitor, walk};
use crate::tflint::module::{Module, Unit};

type Meet<'v, 'm, 'a> = &'v mut dyn FnMut(usize, Reference<'m, 'a>, Severity);

struct Places<'v, 'm, 'a> {
    file: usize,
    bound: Vec<&'a str>,
    hidden: Vec<Span>,
    severity: Severity,
    meet: Meet<'v, 'm, 'a>,
}

const MAX_NAMES: usize = 200;

fn is_skipped(kind: &str, name: &str) -> bool {
    match kind {
        "module" => matches!(name, "source" | "version" | "providers"),
        "import" => matches!(name, "to" | "provider"),
        "resource" | "data" | "ephemeral" | "action" => name == "provider",
        _ => false,
    }
}

pub(super) fn each<'m, 'a>(module: &Module<'m, 'a>, meet: Meet<'_, 'm, 'a>) {
    let mut places = Places {
        file: 0,
        bound: Vec::new(),
        hidden: Vec::new(),
        severity: Severity::Error,
        meet,
    };
    let mut locals = HashSet::new();
    for unit in module.units().iter().rev() {
        let kind = unit.block.name.text;
        match kind {
            "resource" | "data" | "ephemeral" | "action" | "module" | "provider" | "output"
            | "check" | "import" => places.unit(module, unit),
            "variable" => {
                for (file, block) in &unit.blocks {
                    if block.name.text == "validation" {
                        places.block(*file, block);
                    }
                }
            }
            "locals" => {
                for (file, attribute) in unit.attributes.iter().rev() {
                    if locals.insert(attribute.name.text) {
                        places.attribute(*file, attribute);
                    }
                }
            }
            _ => {}
        }
    }
}

impl<'m, 'a> Places<'_, 'm, 'a> {
    fn unit(&mut self, module: &Module<'m, 'a>, unit: &Unit<'m, 'a>) {
        let kind = unit.block.name.text;
        for (file, attribute) in &unit.attributes {
            if module.is_json(*file) {
                json_names(attribute, self);
            }
        }
        self.hidden.sort_by_key(|span| span.start);
        let mut end = 0;
        self.hidden.retain(|span| {
            let is_new = span.end > end;
            end = end.max(span.end);
            is_new
        });
        self.bound.sort_unstable();
        self.bound.dedup();
        let attributes = if self.bound.len() > MAX_NAMES {
            &[][..]
        } else {
            &unit.attributes[..]
        };
        for (file, attribute) in attributes {
            let in_json = module.is_json(*file) && attribute.name.text == "depends_on";
            if !in_json && !is_skipped(kind, attribute.name.text) {
                self.attribute(*file, attribute);
            }
        }
        for (file, block) in &unit.blocks {
            self.block(*file, block);
        }
        self.bound.clear();
        self.hidden.clear();
    }

    fn block(&mut self, file: usize, block: &'m Block<'a>) {
        if limit::step() {
            return;
        }
        match block.name.text {
            "resource" | "data" | "module" | "variable" | "output" | "locals" => {}
            "dynamic" => self.dynamic(file, block),
            "lifecycle" => {
                for item in &block.body.items {
                    if let Item::Block(inner) = item
                        && matches!(inner.name.text, "precondition" | "postcondition")
                    {
                        self.block(file, inner);
                    }
                }
            }
            _ => self.items(file, &block.body.items),
        }
    }

    fn items(&mut self, file: usize, items: &'m [Item<'a>]) {
        for item in items {
            match item {
                Item::Attribute(attribute) => self.attribute(file, attribute),
                Item::Block(inner) => self.block(file, inner),
            }
        }
    }

    fn dynamic(&mut self, file: usize, block: &'m Block<'a>) {
        let attribute = |name: &str| {
            block.body.items.iter().find_map(|item| match item {
                Item::Attribute(attribute) if attribute.name.text == name => Some(attribute),
                _ => None,
            })
        };
        if let Some(collection) = attribute("for_each") {
            self.attribute(file, collection);
        }
        let has_values = attribute("for_each").is_some_and(|all| match &all.value.kind {
            ExprKind::Object(items) => !items.is_empty(),
            ExprKind::Tuple(values) => !values.is_empty(),
            _ => false,
        });
        let name = match attribute("iterator").map(|attribute| &attribute.value.kind) {
            Some(ExprKind::Variable(name)) => Some(*name),
            Some(_) => None,
            None => block.labels.first().map(|label| label.text),
        };
        let Some(name) = name else {
            return;
        };
        let outer = self.bound.len();
        self.bound.push(name);
        if let Some(labels) = attribute("labels") {
            self.attribute(file, labels);
        }
        let outside = self.severity;
        if !has_values {
            self.severity = Severity::Warning;
        }
        for item in &block.body.items {
            if let Item::Block(inner) = item {
                self.items(file, &inner.body.items);
            }
        }
        self.severity = outside;
        self.bound.truncate(outer);
    }

    fn attribute(&mut self, file: usize, attribute: &'m Attribute<'a>) {
        self.file = file;
        let hidden = &self.hidden;
        let severity = self.severity;
        let meet = &mut *self.meet;
        let is_address = attribute.name.text == "depends_on";
        let mut each = |mut found: Reference<'m, 'a>| {
            if is_address {
                let length = if matches!(found.root, "data" | "ephemeral" | "resource") {
                    2
                } else {
                    1
                };
                found.steps = found.steps.get(..length).unwrap_or(found.steps);
            }
            let at = found.base.start;
            let next = hidden.partition_point(|span| span.start <= at);
            let before = next.checked_sub(1).and_then(|index| hidden.get(index));
            if before.is_none_or(|span| span.end <= at) {
                meet(file, found, severity);
            }
        };
        let mut visitor = Visitor::new(&mut each);
        visitor.bound.clone_from(&self.bound);
        visitor.visit(&attribute.value);
    }
}

fn text<'a>(expr: &Expr<'a>) -> Option<&'a str> {
    match &expr.kind {
        ExprKind::Variable(name) => Some(name),
        ExprKind::Template(template) => match template.parts[..] {
            [Part::Literal(name)] => Some(name.text),
            _ => None,
        },
        _ => None,
    }
}

fn entries<'m, 'a>(value: &'m Expr<'a>) -> Vec<&'m (Expr<'a>, Expr<'a>)> {
    match &value.kind {
        ExprKind::Object(items) => items.iter().collect(),
        ExprKind::Tuple(values) => values
            .iter()
            .filter_map(|value| match &value.kind {
                ExprKind::Object(items) => Some(items),
                _ => None,
            })
            .flatten()
            .collect(),
        _ => Vec::new(),
    }
}

fn iterators<'a>(value: &Expr<'a>, places: &mut Places<'_, '_, 'a>) {
    for (name, content) in entries(value) {
        places.bound.extend(text(name));
        let iterator = entries(content)
            .into_iter()
            .filter(|(name, _)| text(name) == Some("iterator"))
            .filter_map(|(_, value)| text(value));
        places.bound.extend(iterator);
    }
}

fn json_names<'a>(attribute: &Attribute<'a>, places: &mut Places<'_, '_, 'a>) {
    if attribute.name.text == "dynamic" {
        iterators(&attribute.value, places);
    }
    walk(&attribute.value, &mut |expr| {
        if let ExprKind::Object(items) = &expr.kind {
            for (name, value) in items {
                match text(name) {
                    Some("dynamic") => iterators(value, places),
                    Some("//") => places.hidden.push(value.span),
                    _ => {}
                }
            }
        }
    });
}
