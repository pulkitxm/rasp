use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{Class, ClassKind, Data, Flags, Id};
use crate::lint::pmd::expressions::accessed;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::{ClassId, Variable, access};
use crate::lint::pmd::typing::{Enums, compiled_names, declared_nodes, is_exhaustive_enum};
use crate::lint::pmd::{File, Violation, tree};

const RULE: Kind = ("ExhaustiveSwitchHasDefault", 3);
const MOST_NAMES: usize = 3;

type Nodes = BTreeMap<ClassId, Id>;

pub fn exhaustive_with_default(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut known = None;
    for (id, node) in file.nodes() {
        let (Data::Switch { selector, cases } | Data::SwitchExpression { selector, cases }) =
            &node.data
        else {
            continue;
        };
        let Some(default) = cases.iter().find(|case| is_default(file, **case)) else {
            continue;
        };
        let types = file.types();
        let ty = types.type_of(tree::strip(file, *selector));
        let Some(tested) = types.class_of(ty) else {
            continue;
        };
        let (enums, nodes) = known.get_or_insert_with(|| (Enums::new(file), declared_nodes(file)));
        let sealed = permitted(file, nodes, tested);
        let is_exhaustive = match &sealed {
            Some(permitted) => covers(file, nodes, permitted, cases),
            None => is_exhaustive_enum(file, enums, id),
        };
        if !is_exhaustive {
            continue;
        }
        let is_expression = matches!(node.data, Data::SwitchExpression { .. });
        let message = if is_necessary(file, id) {
            if only_throws(file, *default) {
                continue;
            }
            "The switch block is exhaustive. The default case should only throw, nothing else."
                .to_owned()
        } else {
            let mut missing = match &sealed {
                Some(permitted) => simple_names(file, permitted),
                None => constants(file, nodes, tested),
            };
            let covered = covered_names(file, cases);
            missing.retain(|name| !covered.contains(name));
            missing.sort();
            match (is_expression, missing.is_empty()) {
                (true, true) => "Remove default case to make sure the compiler keeps checking that all cases are present.".to_owned(),
                (true, false) => format!(
                    "Replace default case with explicit cases ({}) to make sure compiler keeps checking that all cases are present.",
                    shorten(&missing)
                ),
                (false, true) => "Remove default case and use the rule NonExhaustiveSwitch to make sure the switch stays exhaustive.".to_owned(),
                (false, false) => continue,
            }
        };
        report(file, found, RULE, tree::location(file, id), message);
    }
}

fn labels<'f>(file: &'f File<'_>, cases: &'f [Id]) -> impl Iterator<Item = Id> + 'f {
    let labels = cases.iter().map(|case| match file.data(*case) {
        Data::Case { labels, .. } => labels.as_slice(),
        _ => &[],
    });
    labels.flatten().copied()
}

fn is_default(file: &File<'_>, case: Id) -> bool {
    labels(file, &[case]).any(|label| matches!(file.data(label), Data::DefaultCaseLabel))
}

fn permitted(file: &File<'_>, nodes: &Nodes, class: ClassId) -> Option<Vec<ClassId>> {
    let types = file.types();
    let node = *nodes.get(&class)?;
    if !tree::explicit(file, node, Flags::SEALED) {
        return None;
    }
    let declared = tree::class(file, node)?;
    if !declared.permits.is_empty() {
        let named = declared.permits.iter();
        return Some(
            named
                .filter_map(|ty| types.class_of(types.type_of(*ty)))
                .collect(),
        );
    }
    let is_interface = tree::is_interface(declared);
    let extends = |other: &Class<'_>| {
        let above = if is_interface {
            other.implements.as_slice()
        } else {
            other.extends.as_slice()
        };
        above
            .iter()
            .any(|ty| types.class_of(types.type_of(*ty)) == Some(class))
    };
    let named = nodes.iter().filter(|(id, node)| {
        types.class(**id).canonical.is_some()
            && tree::class(file, **node).is_some_and(|other| extends(other))
    });
    Some(named.map(|(id, _)| *id).collect())
}

fn tested_types(file: &File<'_>, cases: &[Id]) -> BTreeSet<ClassId> {
    let types = file.types();
    labels(file, cases)
        .filter_map(|label| {
            let Data::PatternCaseLabel { pattern } = file.data(label) else {
                return None;
            };
            let Data::BindingPattern { variable } = file.data(*pattern) else {
                return None;
            };
            types.class_of(types.type_of(*variable))
        })
        .collect()
}

fn covers(file: &File<'_>, nodes: &Nodes, wanted: &[ClassId], cases: &[Id]) -> bool {
    let tested = tested_types(file, cases);
    wanted.iter().all(|class| {
        tested.contains(class)
            || permitted(file, nodes, *class)
                .is_some_and(|below| below.iter().all(|class| tested.contains(class)))
    })
}

fn only_throws(file: &File<'_>, case: Id) -> bool {
    let is_throw = |id: &Id| matches!(file.data(*id), Data::Throw { .. });
    let statements = match file.data(case) {
        Data::Case {
            rule: true,
            body: Some(body),
            ..
        } => match file.data(*body) {
            Data::Block { statements, .. } => statements.as_slice(),
            _ => std::slice::from_ref(body),
        },
        Data::Case { statements, .. } => statements,
        _ => return false,
    };
    matches!(statements, [only] if is_throw(only))
}

fn is_final(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    match types.reference(id) {
        Some(Variable::Local(node)) => tree::effective(file, node).contains(Flags::FINAL),
        Some(Variable::Field { field, .. }) => types.field(field).flags & access::FINAL != 0,
        _ => false,
    }
}

fn is_necessary(file: &File<'_>, switch: Id) -> bool {
    tree::descendants(file, switch, false).into_iter().any(|id| {
        let above = tree::parent_data(file, id);
        accessed(file, id).is_some()
            && matches!(above, Some(Data::Assignment { target, .. }) if tree::strip(file, *target) == id)
            && is_final(file, id)
    })
}

fn covered_names(file: &File<'_>, cases: &[Id]) -> BTreeSet<String> {
    let types = file.types();
    let tested = tested_types(file, cases);
    let mut names: BTreeSet<String> = tested
        .into_iter()
        .map(|class| types.class(class).simple)
        .collect();
    names.extend(labels(file, cases).filter_map(|label| {
        let Data::ConstantCaseLabel { expr } = file.data(label) else {
            return None;
        };
        accessed(file, tree::strip(file, *expr)).map(str::to_owned)
    }));
    names
}

fn simple_names(file: &File<'_>, classes: &[ClassId]) -> Vec<String> {
    let classes = classes.iter();
    classes
        .map(|class| file.types().class(*class).simple)
        .collect()
}

fn constants(file: &File<'_>, nodes: &Nodes, class: ClassId) -> Vec<String> {
    let Some(node) = nodes.get(&class).copied() else {
        return compiled_names(file, class);
    };
    let declared = tree::class(file, node).filter(|class| class.kind == ClassKind::Enum);
    let members = declared.map_or(&[][..], |class| class.members.as_slice());
    let named = members.iter().filter_map(|id| tree::variable(file, *id));
    named
        .filter(|variable| variable.enum_constant)
        .map(|variable| variable.name.to_owned())
        .collect()
}

fn shorten(names: &[String]) -> String {
    let mut text = names
        .get(..MOST_NAMES.min(names.len()))
        .unwrap_or_default()
        .join(", ");
    if names.len() > MOST_NAMES {
        text.push_str(", ...");
    }
    text
}
