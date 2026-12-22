use super::File;
use super::tree;
use super::types::table;
use super::types::{ClassId, Constant, FieldId, MethodId, Variable, access};
use crate::ast::{Data, Id, LiteralKind};

pub fn truth(file: &File<'_>, expression: Id) -> Option<bool> {
    let folded = file.types().constant(expression)?;
    match folded.value {
        Constant::Bool(value) if folded.is_constant => Some(value),
        _ => None,
    }
}

pub fn annotation(file: &File<'_>, owner: Id, names: &[&str]) -> Option<Id> {
    let modifiers = tree::modifiers(file, owner)?;
    if tree::annotations(file, modifiers).is_empty() {
        return None;
    }
    let types = file.types();
    names
        .iter()
        .filter_map(|name| types.annotation(modifiers, name))
        .min()
}

pub fn is_annotated(file: &File<'_>, owner: Id, names: &[&str]) -> bool {
    annotation(file, owner, names).is_some()
}

pub fn is_exactly(file: &File<'_>, ty: Id, name: &str) -> bool {
    let types = file.types();
    types.is_exactly(types.type_of(ty), name)
}

pub fn is_collection(file: &File<'_>, ty: Id) -> bool {
    let types = file.types();
    types.is_a(ty, "java.util.Collection") || types.is_a(ty, "java.util.Map")
}

pub fn is_on_this(file: &File<'_>, call: Id) -> bool {
    let types = file.types();
    match tree::called(file, call) {
        Some((Some(target), ..)) => matches!(
            tree::stripped(file, target),
            Data::Identifier {
                name: "this" | "super"
            }
        ),
        Some((None, ..)) => {
            let method = types.call(call).sig.sym;
            let is_unresolved = method == MethodId::UNRESOLVED;
            let method = types.method(method);
            is_unresolved
                || method.flags & access::STATIC == 0
                    && tree::enclosing_class(file, call)
                        .is_some_and(|class| types.declared_class(class) == Some(method.owner))
        }
        None => false,
    }
}

pub fn is_exhaustive_enum(file: &File<'_>, switch: Id) -> bool {
    let (Data::Switch { selector, cases } | Data::SwitchExpression { selector, cases }) =
        file.data(switch)
    else {
        return false;
    };
    let types = file.types();
    let class = types.class_of(types.type_of(tree::strip(file, *selector)));
    let Some(class) = class.filter(|class| types.class(*class).flags & access::ENUM != 0) else {
        return false;
    };
    let labels = cases.iter().map(|case| match file.data(*case) {
        Data::Case { labels, guard, .. } => {
            let is_default = |label: &&Id| matches!(file.data(**label), Data::DefaultCaseLabel);
            labels.iter().filter(|label| !is_default(label)).count() + usize::from(guard.is_some())
        }
        _ => 0,
    });
    labels.sum::<usize>() == constants(file, class)
}

fn constants(file: &File<'_>, class: ClassId) -> usize {
    let types = file.types();
    if let Some(declared) = declared_node(file, class).and_then(|id| tree::class(file, id)) {
        let is_constant = |member: &&Id| {
            tree::variable(file, **member).is_some_and(|variable| variable.enum_constant)
        };
        return declared.members.iter().filter(is_constant).count();
    }
    let path = types.class(class).binary.replace('.', "/");
    table::find(&path).map_or(0, |entry| {
        let members = entry.members();
        members
            .filter(|member| member.kind == b'F' && member.flags & access::ENUM != 0)
            .count()
    })
}

pub fn declared_node(file: &File<'_>, class: ClassId) -> Option<Id> {
    let types = file.types();
    tree::classes(file)
        .map(|(id, _)| id)
        .find(|id| types.declared_class(*id) == Some(class))
}

pub fn is_zero(file: &File<'_>, id: Id) -> bool {
    let id = tree::strip(file, id);
    let is_number = matches!(
        file.data(id),
        Data::Literal {
            kind: LiteralKind::Int | LiteralKind::Long
        }
    );
    is_number
        && file
            .types()
            .constant(id)
            .is_some_and(|folded| matches!(folded.value, Constant::Int(0) | Constant::Long(0)))
}

pub fn is_same_variable(file: &File<'_>, mut one: Id, mut two: Id) -> bool {
    let is_own = |id: Id| {
        matches!(file.data(id), Data::MemberSelect { expr, .. }
            if matches!(tree::stripped(file, *expr), Data::Identifier { name: "this" }))
    };
    loop {
        (one, two) = (tree::strip(file, one), tree::strip(file, two));
        let is_this = |id: Id| matches!(file.data(id), Data::Identifier { name: "this" });
        if is_this(one) || is_this(two) {
            return is_this(one) && is_this(two);
        }
        let Some(declared) = symbol(file, one) else {
            return false;
        };
        if symbol(file, two) != Some(declared) {
            return false;
        }
        match (file.data(one), file.data(two)) {
            (Data::Identifier { .. }, Data::Identifier { .. }) => return true,
            (Data::MemberSelect { expr, .. }, Data::MemberSelect { expr: other, .. }) => {
                (one, two) = (*expr, *other);
            }
            _ => return is_own(one) || is_own(two),
        }
    }
}

fn symbol(file: &File<'_>, id: Id) -> Option<(Option<Id>, Option<FieldId>)> {
    file.types().reference(id).map(|variable| match variable {
        Variable::Local(node) => (Some(node), None),
        Variable::Field { field, .. } => (None, Some(field)),
    })
}
