use crate::ast::{Class, ClassKind, Data, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};
use std::collections::BTreeSet;

const CONSTANTS: Kind = ("ConstantsInInterface", 3);
const DEFAULT: Kind = ("DefaultLabelNotLastInSwitch", 3);
const DOUBLE_BRACE: Kind = ("DoubleBraceInitialization", 3);
const LABEL: Kind = ("UnusedLabel", 3);
const ONE_PER_LINE: Kind = ("OneDeclarationPerLine", 4);

pub(super) fn constants_in_interface(file: &File<'_>, found: &mut Vec<Violation>) {
    let is_method = |id: &Id| matches!(file.data(*id), Data::Method(_));
    for (_, class) in tree::classes(file) {
        if class.kind != ClassKind::Interface || class.members.iter().any(is_method) {
            continue;
        }
        for member in &class.members {
            if tree::variable(file, *member).is_some() && tree::is_first_declarator(file, *member) {
                let message = "Using constants in interfaces is a bad practice.";
                let span = tree::name_span(file, *member);
                report(file, found, CONSTANTS, span, message);
            }
        }
    }
}

pub(super) fn default_label_not_last(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let (Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. }) = &node.data else {
            continue;
        };
        let Some((_, others)) = cases.split_last() else {
            continue;
        };
        for case in others {
            let Data::Case { labels, .. } = file.data(*case) else {
                continue;
            };
            let is_default = |id: &Id| matches!(file.data(*id), Data::DefaultCaseLabel);
            if let Some(last) = labels.last()
                && labels.iter().any(is_default)
            {
                let span = (file.ast[*case].start, file.ast[*last].end);
                let message = "The default label should be the last label in a switch statement or expression";
                report(file, found, DEFAULT, span, message);
            }
        }
    }
}

pub(super) fn double_brace(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in tree::classes(file) {
        let [only] = class.members.as_slice() else {
            continue;
        };
        let is_initializer = matches!(
            file.data(*only),
            Data::Block {
                is_static: false,
                ..
            }
        );
        if is_initializer && is_created(file, id, class) {
            let message = "Double-brace initialization should be avoided";
            report(file, found, DOUBLE_BRACE, tree::span(file, *only), message);
        }
    }
}

fn is_created(file: &File<'_>, id: Id, class: &Class<'_>) -> bool {
    let owner = file.parent(id).and_then(|call| file.parent(call));
    let is_constant = owner
        .and_then(|owner| tree::variable(file, owner))
        .is_some_and(|owner| owner.enum_constant);
    tree::is_anonymous(class)
        && !is_constant
        && tree::empty_declarations(file, id, class).is_empty()
}

pub(super) fn one_declaration_per_line(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut check = |list: &[Id]| {
        for run in tree::runs(file, list).filter(|run| run.len() > 1) {
            let lines: BTreeSet<usize> = run
                .iter()
                .map(|id| file.line_index(tree::name_span(file, *id).0))
                .collect();
            if let Some(first) = run.first().filter(|_| lines.len() < run.len()) {
                let message = "Use one line for each declaration, it enhances code readability.";
                let span = tree::name_span(file, *first);
                report(file, found, ONE_PER_LINE, span, message);
            }
        }
    };
    for (_, node) in file.nodes() {
        match &node.data {
            Data::Class(class) => check(&class.members),
            Data::Block { statements, .. } | Data::Case { statements, .. } => check(statements),
            _ => {}
        }
    }
}

pub(super) fn unused_label(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut used = BTreeSet::new();
    let is_labeled = |_, data: &Data<'_>| matches!(data, Data::Labeled { .. });
    let mut nearest = None;
    for (id, node) in file.nodes() {
        let (Data::Break { label: Some(label) } | Data::Continue { label: Some(label) }) =
            node.data
        else {
            continue;
        };
        let nearest = nearest.get_or_insert_with(|| tree::nearest(file, is_labeled));
        let mut around = tree::lookup(nearest, id);
        while let Some(target) = around {
            if matches!(file.data(target), Data::Labeled { label: name, .. } if *name == label) {
                _ = used.insert(target);
            }
            around = file
                .parent(target)
                .and_then(|above| tree::lookup(nearest, above));
        }
    }
    for (id, node) in file.nodes() {
        if let Data::Labeled { label, .. } = node.data
            && !used.contains(&id)
        {
            let message = format!("Avoid unused labels such as '{label}'.");
            report(file, found, LABEL, tree::span(file, id), message);
        }
    }
}
