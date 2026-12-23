use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use crate::lint::pmd::expressions::{boolean, constructor_call};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{Constant, Ty, access};
use crate::lint::pmd::{File, Violation};

const CHARSETS: Kind = ("UseStandardCharsets", 3);
const EMPTY: Kind = ("UseCollectionIsEmpty", 3);
const LITERALS: Kind = ("LiteralsFirstInComparisons", 3);
const WRAPPER: Kind = ("PrimitiveWrapperInstantiation", 3);

const STANDARD: [&str; 9] = [
    "US-ASCII",
    "ISO-8859-1",
    "UTF-8",
    "UTF-16BE",
    "UTF-16LE",
    "UTF-16",
    "UTF-32BE",
    "UTF-32LE",
    "UTF-32",
];
const WRAPPERS: [&str; 7] = [
    "java.lang.Double",
    "java.lang.Float",
    "java.lang.Long",
    "java.lang.Integer",
    "java.lang.Short",
    "java.lang.Byte",
    "java.lang.Character",
];

pub(super) fn invocations(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        if let Some((ty, args)) = constructor_call(file, id) {
            wrapper(file, id, ty, args, found);
            charset(file, id, args, found);
        } else if let Some((target, name, args)) = tree::called(file, id) {
            match (target, name, args) {
                (Some(target), "size", []) => size(file, id, target, found),
                (Some(target), _, [arg]) => literal_first(file, (id, name), target, *arg, found),
                _ => {}
            }
            if name == "valueOf"
                && args.len() == 1
                && file.types().matches(id, "java.lang.Boolean#valueOf(_)")
            {
                boolean_value(file, id, args, false, found);
            }
            charset(file, id, args, found);
        }
    }
}

fn text(file: &File<'_>, id: Id) -> Option<String> {
    let folded = file.types().constant(id)?;
    match folded.value {
        Constant::Text(text) if folded.is_constant => Some(text.to_string()),
        _ => None,
    }
}

fn literal_first(
    file: &File<'_>,
    (id, name): (Id, &str),
    target: Id,
    arg: Id,
    found: &mut Vec<Violation>,
) {
    let is_compared = match name {
        "equals" => {
            let call = file.types().call(id);
            call.is_failed || *call.sig.params == [Ty::OBJECT]
        }
        "equalsIgnoreCase" | "compareTo" | "compareToIgnoreCase" | "contentEquals" => {
            let owner = file.types().call(id).sig.owner;
            file.types().is_exactly(owner, "java.lang.String")
        }
        _ => false,
    };
    if is_compared && text(file, arg).is_some() && text(file, target).is_none() {
        let message = "Position literals first in String comparisons";
        report(file, found, LITERALS, tree::location(file, id), message);
    }
}

fn size(file: &File<'_>, id: Id, target: Id, found: &mut Vec<Violation>) {
    let is_collection = || {
        ["java.util.Collection", "java.util.Map"]
            .iter()
            .any(|name| file.types().is_a(target, name))
    };
    if is_zero_checked(file, id) && is_collection() {
        let message = "Substitute calls to size() == 0 (or size() != 0, size() > 0, size() < 1) with calls to isEmpty()";
        report(file, found, EMPTY, tree::location(file, id), message);
    }
}

fn is_zero_checked(file: &File<'_>, id: Id) -> bool {
    let Some(Data::Binary { op, left, right }) = tree::parent_data(file, id) else {
        return false;
    };
    let is_first = tree::strip(file, *left) == id;
    let other = tree::strip(file, if is_first { *right } else { *left });
    let wanted = match op {
        BinaryOp::Equal | BinaryOp::NotEqual => 0,
        BinaryOp::Less | BinaryOp::GreaterEqual => i64::from(is_first),
        BinaryOp::Greater | BinaryOp::LessEqual => i64::from(!is_first),
        _ => return false,
    };
    let is_integral = matches!(
        file.data(other),
        Data::Literal {
            kind: LiteralKind::Int | LiteralKind::Long
        }
    );
    let value = file.types().constant(other).map(|folded| folded.value);
    is_integral
        && match value {
            Some(Constant::Int(value)) => i64::from(value) == wanted,
            Some(Constant::Long(value)) => value & 0xffff_ffff == wanted,
            _ => false,
        }
}

fn is_standard(text: &str) -> bool {
    let text = text.to_uppercase();
    STANDARD.contains(&text.as_str())
}

fn charset(file: &File<'_>, id: Id, args: &[Id], found: &mut Vec<Violation>) {
    let types = file.types();
    for (at, arg) in args.iter().enumerate() {
        if !types.is_expression(*arg) || !text(file, *arg).is_some_and(|text| is_standard(&text)) {
            continue;
        }
        let called = types.call(id).sig;
        let is_name = args.len() == 1
            && types.matches(id, "java.nio.charset.Charset#forName(java.lang.String)");
        let has_better = || {
            at < called.params.len()
                && types.overloads(id).iter().any(|other| {
                    let is_public = types.method(other.sym).flags & access::PUBLIC != 0;
                    is_public
                        && other.params.len() == called.params.len()
                        && called
                            .params
                            .iter()
                            .zip(other.params.iter())
                            .enumerate()
                            .all(|(index, (own, other))| {
                                if index == at {
                                    types.is_exactly(*other, "java.nio.charset.Charset")
                                } else {
                                    types.is_same(*own, *other)
                                }
                            })
                })
        };
        if is_name || has_better() {
            let message = "Please use StandardCharsets constants";
            report(file, found, CHARSETS, tree::location(file, id), message);
        }
    }
}

fn wrapper(file: &File<'_>, id: Id, ty: Id, args: &[Id], found: &mut Vec<Violation>) {
    let types = file.types();
    if WRAPPERS.iter().any(|name| types.is_a(ty, name)) {
        let name = tree::simple_name(file, ty).unwrap_or_default();
        let message = format!("Do not use `new {name}(...)`, prefer `{name}.valueOf(...)`");
        report(file, found, WRAPPER, tree::location(file, id), message);
    } else if types.is_a(ty, "java.lang.Boolean") {
        boolean_value(file, id, args, true, found);
    }
}

fn boolean_value(file: &File<'_>, id: Id, args: &[Id], is_new: bool, found: &mut Vec<Violation>) {
    let [arg] = args else {
        return;
    };
    let arg = tree::strip(file, *arg);
    let (start, end) = tree::span(file, arg);
    let is_text = matches!(
        file.data(arg),
        Data::Literal {
            kind: LiteralKind::String | LiteralKind::TextBlock
        }
    );
    let (written, wanted) = if is_text {
        match file.text(start, end) {
            "\"true\"" => ("\"true\"", "TRUE"),
            "\"false\"" => ("\"false\"", "FALSE"),
            _ => ("\"...\"", "valueOf"),
        }
    } else {
        match boolean(file, arg) {
            Some(true) => ("true", "TRUE"),
            Some(false) => ("false", "FALSE"),
            None if is_new => ("...", "valueOf"),
            None => return,
        }
    };
    let called = if is_new {
        "new Boolean"
    } else {
        "Boolean.valueOf"
    };
    let message = format!("Do not use `{called}({written})`, prefer `Boolean.{wanted}`");
    report(file, found, WRAPPER, tree::location(file, id), message);
}
