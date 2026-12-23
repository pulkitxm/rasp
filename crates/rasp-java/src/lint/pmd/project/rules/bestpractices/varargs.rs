use crate::ast::{Data, Id, Method};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::{Executable, Ty};
use crate::lint::pmd::utility::is_main;
use crate::lint::pmd::{File, Violation, tree};

const EXPLICIT: Kind = ("UnnecessaryVarargsArrayCreation", 3);
const VARARGS: Kind = ("UseVarargs", 4);

pub(super) fn array_parameters(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        let Some(param) = method.params.last().filter(|_| !method.compact) else {
            continue;
        };
        if is_array(file, *param) && !is_fixed(file, id, method) {
            let message = "Consider using varargs for methods or constructors which take an array the last parameter.";
            report(file, found, VARARGS, tree::span(file, *param), message);
        }
    }
}

fn is_fixed(file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
    let owner = file.parent(id).and_then(|owner| tree::class(file, owner));
    !method.constructor
        && (file.types().overridden(id).is_some()
            || owner.is_some_and(|owner| is_main(file, owner, id, method)))
}

fn is_array(file: &File<'_>, param: Id) -> bool {
    let Some(ty) = tree::variable(file, param).and_then(|param| param.ty) else {
        return false;
    };
    let node = &file.ast[ty];
    if file.text(node.start, node.end).ends_with("...") {
        return false;
    }
    let mut element = ty;
    loop {
        element = match file.data(element) {
            Data::ArrayType { element } => *element,
            Data::AnnotatedType { ty, .. } => *ty,
            _ => break,
        };
    }
    let is_array = element != ty && file.types().component(file.types().type_of(ty)).is_some();
    is_array
        && !matches!(file.data(element), Data::PrimitiveType { name: "byte" })
        && !file.types().is_a(element, "java.lang.Byte")
}

pub(super) fn explicit_arrays(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, node) in file.nodes() {
        if !matches!(
            node.data,
            Data::NewArray {
                initializers: Some(_),
                ty: Some(_),
                ..
            }
        ) {
            continue;
        }
        let Some(call) = tree::parent(file, id) else {
            continue;
        };
        let (Data::MethodInvocation { args, .. } | Data::NewClass { args, .. }) = file.data(call)
        else {
            continue;
        };
        if args.last().map(|arg| tree::strip(file, *arg)) != Some(id) {
            continue;
        }
        let info = types.call(call);
        let ty = types.type_of(id);
        let is_formal = |last: &Ty| types.is_same(ty, *last);
        if !info.is_failed
            && !info.is_varargs
            && types.is_declared_varargs(&info.sig)
            && info.sig.params.last().is_some_and(is_formal)
        {
            let others = types.siblings(&info.sig);
            if !is_required(file, args, ty, id, &others) {
                let message = "Unnecessary explicit array creation for varargs method call";
                report(file, found, EXPLICIT, tree::location(file, id), message);
            }
        }
    }
}

fn is_required(file: &File<'_>, args: &[Id], ty: Ty, array: Id, others: &[Executable]) -> bool {
    let types = file.types();
    let Some(component) = types.component(ty) else {
        return false;
    };
    let Data::NewArray {
        initializers: Some(values),
        ..
    } = file.data(array)
    else {
        return false;
    };
    if types.is_unresolved(component) {
        return false;
    }
    let leading = args.split_last().map_or(&[][..], |(_, leading)| leading);
    let mut given: Vec<Ty> = leading
        .iter()
        .map(|arg| types.type_of(tree::strip(file, *arg)))
        .collect();
    given.extend(values.iter().map(|_| component));
    others.iter().any(|other| applies(file, other, &given))
}

fn applies(file: &File<'_>, other: &Executable, given: &[Ty]) -> bool {
    let types = file.types();
    let fits = |formals: &[Ty]| {
        let mut pairs = given.iter().zip(formals);
        pairs.all(|(from, to)| types.converts(*from, *to))
    };
    if given.len() == other.formals.len() && fits(&other.formals) {
        return true;
    }
    let Some((last, leading)) = other.formals.split_last() else {
        return false;
    };
    let Some(component) = types.component(*last).filter(|_| other.is_varargs) else {
        return false;
    };
    let Some(rest) = given.get(leading.len()..) else {
        return false;
    };
    let component = types.bound_of(component);
    fits(leading) && rest.iter().all(|from| types.converts(*from, component))
}
