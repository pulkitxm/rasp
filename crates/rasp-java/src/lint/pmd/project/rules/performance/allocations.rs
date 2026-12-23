use super::support::{is_loop, receiver, statement_after};
use crate::ast::{Data, Id};
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::{File, Violation, tree};

const RULE: Kind = ("AvoidInstantiatingObjectsInLoops", 3);

pub(super) fn in_loops(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let is_allocation = matches!(node.data, Data::NewArray { ty: Some(_), .. })
            || constructor_call(file, id).is_some();
        if !is_allocation || !is_repeated(file, id) {
            continue;
        }
        let leaves = matches!(
            tree::parent_data(file, id),
            Some(Data::Throw { .. } | Data::Return { .. })
        );
        if !leaves
            && !is_before_break(file, id)
            && !is_array_element(file, id)
            && !is_in_collection_call(file, id)
        {
            let message = "Avoid instantiating new objects inside loops";
            report(file, found, RULE, tree::location(file, id), message);
        }
    }
}

fn is_repeated(file: &File<'_>, id: Id) -> bool {
    let mut child = id;
    for above in file.ancestors(id) {
        let data = file.data(above);
        let is_outside = match data {
            Data::For { init, .. } => init.contains(&child),
            Data::ForEach { expr, .. } => *expr == child,
            _ => false,
        };
        if is_loop(data) && !is_outside {
            return true;
        }
        child = above;
    }
    false
}

fn is_before_break(file: &File<'_>, id: Id) -> bool {
    let mut child = id;
    for above in file.ancestors(id) {
        if matches!(file.data(above), Data::Block { .. }) {
            return statement_after(file, child)
                .is_some_and(|next| matches!(file.data(next), Data::Break { .. }));
        }
        child = above;
    }
    false
}

fn is_array_element(file: &File<'_>, id: Id) -> bool {
    let mut child = id;
    for above in file.ancestors(id) {
        if let Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. } =
            file.data(above)
        {
            return *value == child
                && matches!(tree::stripped(file, *target), Data::ArrayAccess { .. });
        }
        child = above;
    }
    false
}

fn is_in_collection_call(file: &File<'_>, id: Id) -> bool {
    let mut child = id;
    for above in file.ancestors(id) {
        if let Some((Some(_), _, args)) = tree::called(file, above)
            && args.contains(&child)
            && receiver(file, above)
                .is_some_and(|target| file.types().is_a(target, "java.util.Collection"))
        {
            return true;
        }
        child = above;
    }
    false
}
