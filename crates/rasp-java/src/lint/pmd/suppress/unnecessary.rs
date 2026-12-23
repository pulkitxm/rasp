use super::{Used, markers, parts};
use crate::ast::{Class, ClassKind, Data, Id};
use crate::lint::pmd::report::report;
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::types::NameKind;
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, Violation};

pub(super) const RULE: &str = "UnnecessaryWarningSuppression";

pub(super) fn report_unused(
    file: &File<'_>,
    used: &Used,
    priority: u8,
    found: &mut Vec<Violation>,
) {
    let kind = (RULE, priority);
    for (start, end) in markers(file) {
        if !used.lines.contains(&file.line(start)) {
            let last = u32::try_from(file.source.len()).unwrap_or(u32::MAX);
            let span = (start, end.saturating_add(1).min(last));
            report(
                file,
                found,
                kind,
                span,
                "Unnecessary PMD suppression comment",
            );
        }
    }
    for (id, node) in file.nodes() {
        let Data::Annotation { ty, .. } = node.data else {
            continue;
        };
        if !is_exactly(file, ty, "java.lang.SuppressWarnings") {
            continue;
        }
        let parts = parts(file, id);
        let is_idle = |value: Id, warning: &str| {
            !used.parts.contains(&value)
                && !file.hiding.borrow().contains(&value)
                && is_for_pmd(file, id, warning)
        };
        let idle: Vec<_> = parts
            .iter()
            .filter(|part| is_idle(part.value, &part.warning))
            .collect();
        if !idle.is_empty() && idle.len() == parts.len() {
            let message = "Unnecessary @SuppressWarnings annotation";
            report(file, found, kind, tree::span(file, id), message);
            continue;
        }
        for part in idle {
            let warning = &part.warning;
            let message =
                format!("Unnecessary suppression \"{warning}\" in @SuppressWarnings annotation");
            report(file, found, kind, tree::location(file, part.value), message);
        }
    }
}

fn is_for_pmd(file: &File<'_>, annotation: Id, warning: &str) -> bool {
    super::is_own(warning) || warning == "unused" && is_all_used(file, annotation)
}

fn is_all_used(file: &File<'_>, annotation: Id) -> bool {
    let mut above = file.ancestors(annotation);
    let Some(modifiers) = above.next() else {
        return false;
    };
    let Some(owner) = above
        .next()
        .filter(|_| matches!(file.data(modifiers), Data::Modifiers { .. }))
    else {
        return false;
    };
    match file.data(owner) {
        Data::Variable(_) if tree::role(file, owner) == tree::Role::Field => {
            let class = file
                .parent(owner)
                .and_then(|class| tree::class(file, class));
            let members = class.map_or(&[][..], |class| class.members.as_slice());
            let mut declared = members
                .iter()
                .filter(|field| tree::modifiers(file, **field) == Some(modifiers));
            !declared.any(|field| has_unused(file, *field))
        }
        Data::Class(class) => is_used_private(file, owner, class) && !has_unused(file, owner),
        _ => false,
    }
}

fn has_unused(file: &File<'_>, owner: Id) -> bool {
    let types = file.types();
    let is_unread = |id: Id| {
        tree::variable(file, id).is_some()
            && !types
                .usages(id)
                .iter()
                .any(|usage| !tree::is_written(file, *usage))
    };
    is_unread(owner)
        || tree::descendants(file, owner, true)
            .into_iter()
            .any(|id| is_unread(id) || is_unused_parameter(file, id))
}

fn is_unused_parameter(file: &File<'_>, id: Id) -> bool {
    let Data::TypeParameter { name, .. } = file.data(id) else {
        return false;
    };
    let Some(owner) = file.parent(id) else {
        return false;
    };
    let is_use = |id: Id| {
        matches!(file.data(id), Data::Identifier { name: used } if used == name)
            && file.types().is_type(id)
    };
    !tree::descendants(file, owner, true).into_iter().any(is_use)
}

fn is_used_private(file: &File<'_>, id: Id, class: &Class<'_>) -> bool {
    let outer = file
        .ancestors(id)
        .filter(|above| tree::class(file, *above).is_some());
    let is_private = std::iter::once(id)
        .chain(outer)
        .map(|class| tree::visibility(file, class))
        .min()
        == Some(Visibility::Private);
    let types = file.types();
    let own = types.declared_class(id);
    let is_use = |name: Id| {
        matches!(
            file.data(name),
            Data::Identifier { .. } | Data::MemberSelect { .. }
        ) && (types.is_type(name) || types.name_kind(name) == NameKind::Type)
            && types.class_of(types.type_of(name)) == own
    };
    let Data::CompilationUnit { types: tops, .. } = file.data(file.root) else {
        return false;
    };
    is_private
        && matches!(class.kind, ClassKind::Class | ClassKind::Interface)
        && tops
            .iter()
            .any(|top| tree::descendants(file, *top, false).into_iter().any(is_use))
}
