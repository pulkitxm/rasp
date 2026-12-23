use super::super::report::{Kind, report};
use super::super::tree::{self, Visibility};
use super::super::types::{MethodId, access};
use super::super::{File, Violation};
use crate::ast::{Data, Flags, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;

const RULE: Kind = ("UselessOverridingMethod", 3);

pub(super) fn useless(file: &File<'_>, found: &mut Vec<Violation>) {
    useless_methods(file, found, false);
}

pub(crate) fn useless_overriding(options: &mut Options<'_>) -> Check {
    let ignores_annotations = options.flag("ignoreAnnotations", false);
    Box::new(move |file, found| useless_methods(file, found, ignores_annotations))
}

fn useless_methods(file: &File<'_>, found: &mut Vec<Violation>, ignores_annotations: bool) {
    for (id, method) in tree::methods(file) {
        if method.constructor || is_exempt(file, id, method) {
            continue;
        }
        if let Some(call) = only_call(file, method)
            && is_on_super(file, call, method)
            && (ignores_annotations || !has_other_annotation(file, id))
            && is_same_method(file, id, call)
        {
            let message = "Overriding method merely calls super";
            report(file, found, RULE, tree::name_span(file, id), message);
        }
    }
}

fn is_exempt(file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
    let is = |flag| tree::explicit(file, id, flag);
    is(Flags::FINAL)
        || is(Flags::NATIVE)
        || is(Flags::SYNCHRONIZED)
        || method.name == "clone" && method.params.is_empty() && !is(Flags::STATIC)
}

fn only_call(file: &File<'_>, method: &Method<'_>) -> Option<Id> {
    let [statement] = tree::block(file, method.body?)? else {
        return None;
    };
    let expr = match file.data(*statement) {
        Data::ExpressionStatement { expr } | Data::Return { expr: Some(expr) } => *expr,
        _ => return None,
    };
    Some(tree::strip(file, expr))
}

fn is_on_super(file: &File<'_>, call: Id, method: &Method<'_>) -> bool {
    let Some((Some(owner), _, args)) = tree::called(file, call) else {
        return false;
    };
    matches!(file.data(owner), Data::Identifier { name: "super" })
        && args.len() == method.params.len()
        && args.iter().zip(&method.params).all(|(arg, param)| {
            let arg = tree::strip(file, *arg);
            tree::accessed(file, arg).is_some() && file.types().declaration(arg) == Some(*param)
        })
}

fn is_same_method(file: &File<'_>, id: Id, call: Id) -> bool {
    let types = file.types();
    let Some(above) = types.overridden(id) else {
        return false;
    };
    if above.sym == MethodId::UNRESOLVED {
        return false;
    }
    let call = types.call(call);
    if call.is_failed || !types.is_same_method(&call.sig, &above) {
        return false;
    }
    let above = types.method(above.sym);
    let own = match tree::visibility(file, id) {
        Visibility::Public => access::PUBLIC,
        Visibility::Protected => access::PROTECTED,
        Visibility::Private => access::PRIVATE,
        _ => 0,
    };
    let is_same_package = || {
        let class = tree::enclosing_class(file, id).and_then(|class| types.declared_class(class));
        class.is_some_and(|class| types.class(class).package == types.class(above.owner).package)
    };
    own == above.flags & access::VISIBILITY && (own != access::PROTECTED || is_same_package())
}

fn has_other_annotation(file: &File<'_>, id: Id) -> bool {
    let modifiers = tree::modifiers(file, id);
    let annotations = modifiers.map_or(&[][..], |id| tree::annotations(file, id));
    annotations.iter().any(|annotation| {
        !matches!(file.data(*annotation), Data::Annotation { ty, .. }
            if file.types().is_a(*ty, "java.lang.SuppressWarnings")
                || file.types().is_a(*ty, "java.lang.Override"))
    })
}
