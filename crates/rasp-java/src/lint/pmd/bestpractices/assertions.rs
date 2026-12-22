use crate::ast::{BinaryOp, Data, Id, UnaryOp};
use crate::lint::pmd::expressions::{boolean, equality, is_null};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{Constant, Invocation, Ty};
use crate::lint::pmd::{File, Violation};

const SIMPLIFIABLE: Kind = ("SimplifiableTestAssertion", 3);

const CONTAINERS: [&str; 6] = [
    "org.junit.Assert",
    "org.junit.jupiter.api.Assertions",
    "org.hamcrest.MatcherAssert",
    "org.testng.Assert",
    "junit.framework.Assert",
    "junit.framework.TestCase",
];
const EQUALS: &str = "_#equals(java.lang.Object)";

pub fn simplifiable(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let Some((_, name, args)) = tree::called(file, id) else {
            continue;
        };
        let (is_condition, is_positive) = match name {
            "assertTrue" => (true, true),
            "assertFalse" => (true, false),
            "assertEquals" => (false, true),
            "assertNotEquals" => (false, false),
            _ => continue,
        };
        let call = file.types().call(id);
        if call.is_failed || !is_container(file, call.sig.owner) {
            continue;
        }
        let better = if is_condition {
            simpler_condition(file, &call, args, is_positive)
        } else {
            simpler_comparison(file, &call, args, is_positive)
        };
        if let Some(better) = better {
            let message = format!("Assertion may be simplified using {better}");
            report(file, found, SIMPLIFIABLE, tree::location(file, id), message);
        }
    }
}

fn is_container(file: &File<'_>, owner: Ty) -> bool {
    let types = file.types();
    types.class_of(owner).is_some_and(|class| {
        let class = types.class(class);
        CONTAINERS.contains(&class.binary.as_str())
            || types.is_subtype_of(owner, "junit.framework.Assert")
    })
}

fn simpler_condition(
    file: &File<'_>,
    call: &Invocation,
    args: &[Id],
    is_true: bool,
) -> Option<&'static str> {
    let types = file.types();
    let at = call.sig.params.iter().position(|ty| *ty == Ty::BOOLEAN)?;
    let condition = tree::strip(file, *args.get(at)?);
    if let Some((op, left, right)) = equality(file, condition) {
        let is_positive = (op == BinaryOp::Equal) == is_true;
        let names = if is_null(file, left) || is_null(file, right) {
            ["assertNull", "assertNotNull"]
        } else if [left, right]
            .iter()
            .any(|side| types.type_of(*side).is_primitive())
        {
            ["assertEquals", "assertNotEquals"]
        } else {
            ["assertSame", "assertNotSame"]
        };
        return Some(names[usize::from(!is_positive)]);
    }
    let pick = |names: [&'static str; 2]| Some(names[usize::from(!is_true)]);
    match file.data(condition) {
        Data::Unary {
            op: UnaryOp::Not,
            expr,
        } => {
            if types.matches(tree::strip(file, *expr), EQUALS) {
                pick(["assertNotEquals", "assertEquals"])
            } else {
                pick(["assertFalse", "assertTrue"])
            }
        }
        Data::InstanceOf { target, .. } => {
            let is_type = !matches!(
                file.data(*target),
                Data::BindingPattern { .. } | Data::DeconstructionPattern { .. }
            );
            let is_offered =
                is_true && is_type && types.declares_method(call.sig.owner, "assertInstanceOf");
            is_offered.then_some("assertInstanceOf")
        }
        _ if types.matches(condition, EQUALS) => pick(["assertEquals", "assertNotEquals"]),
        _ => None,
    }
}

fn simpler_comparison(
    file: &File<'_>,
    call: &Invocation,
    args: &[Id],
    is_equal: bool,
) -> Option<&'static str> {
    let types = file.types();
    let params = &call.sig.params;
    let has_message_first = params.len() > 2
        && params
            .first()
            .is_some_and(|first| types.is_exactly(*first, "java.lang.String"))
        && ["org.junit.Assert", "junit.framework.Assert"]
            .iter()
            .any(|name| types.is_subtype_of(call.sig.owner, name));
    let compared = args.get(usize::from(has_message_first)..)?;
    if args.len() < 2 {
        return None;
    }
    let [left, right, ..] = compared else {
        return None;
    };
    let (left, right) = (tree::strip(file, *left), tree::strip(file, *right));
    if is_equal && is_different(file, left, right) && !params.iter().any(|ty| is_floating(*ty)) {
        return Some("fail");
    }
    let (value, other) = match (boolean(file, left), boolean(file, right)) {
        (Some(value), None) => (value, right),
        (None, Some(value)) => (value, left),
        _ => {
            let has_null = is_null(file, left) || is_null(file, right);
            let better = if is_equal {
                "assertNull"
            } else {
                "assertNotNull"
            };
            return has_null.then_some(better);
        }
    };
    let better = if value == is_equal {
        "assertTrue"
    } else {
        "assertFalse"
    };
    (types.type_of(other) == Ty::BOOLEAN).then_some(better)
}

const fn is_floating(ty: Ty) -> bool {
    matches!(ty, Ty::FLOAT | Ty::DOUBLE)
}

fn is_different(file: &File<'_>, left: Id, right: Id) -> bool {
    let types = file.types();
    let value = |id: Id| {
        let folded = types.constant(id)?;
        folded.is_constant.then_some(folded.value)
    };
    let (Some(one), Some(other)) = (value(left), value(right)) else {
        return false;
    };
    let is_same = match (&one, &other) {
        (Constant::Float(one), Constant::Float(other)) => {
            one.to_bits() == other.to_bits() || one.is_nan() && other.is_nan()
        }
        (Constant::Double(one), Constant::Double(other)) => {
            one.to_bits() == other.to_bits() || one.is_nan() && other.is_nan()
        }
        _ => one == other,
    };
    !is_same && types.is_same(types.type_of(left), types.type_of(right))
}
