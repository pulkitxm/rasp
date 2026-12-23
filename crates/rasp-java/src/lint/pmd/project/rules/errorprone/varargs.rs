use crate::ast::{Data, Id};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{Ty, access};
use crate::lint::pmd::{File, Violation};

const CONFUSING: Kind = ("ConfusingArgumentToVarargsMethod", 3);

pub(super) fn confusing(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let (Data::MethodInvocation { args, .. } | Data::NewClass { args, .. }) = &node.data else {
            continue;
        };
        let Some(last) = args.last().map(|last| tree::strip(file, *last)) else {
            continue;
        };
        let Some(component) = confused(file, id, last) else {
            continue;
        };
        let name = file.types().print_short(component);
        let is_written = matches!(
            file.data(last),
            Data::NewArray {
                initializers: Some(_),
                ..
            }
        );
        let advice = if is_written {
            ", or pass varargs parameters separately to clarify intent"
        } else {
            " to clarify intent"
        };
        let message = format!(
            "Unclear if a varargs or non-varargs call is intended. Cast to {name} or {name}[]{advice}."
        );
        report(file, found, CONFUSING, tree::location(file, last), message);
    }
}

fn confused(file: &File<'_>, call: Id, last: Id) -> Option<Ty> {
    let types = file.types();
    let call = types.call(call);
    if call.is_failed || call.is_varargs || types.method(call.sig.sym).flags & access::VARARGS == 0
    {
        return None;
    }
    let formal = *call.sig.params.last()?;
    let component = types.component(formal)?;
    let given = types.type_of(last);
    let mut element = given;
    while let Some(component) = types.component(element) {
        element = component;
    }
    let is_unknown = matches!(element, Ty::UNKNOWN | Ty::ERROR);
    let is_confusing =
        !is_unknown && types.is_assignable(given, component) && !types.is_same(given, formal);
    is_confusing.then_some(component)
}
