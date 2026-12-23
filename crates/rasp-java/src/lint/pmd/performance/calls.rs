use crate::ast::Data;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::Constant;
use crate::lint::pmd::typing::is_zero;
use crate::lint::pmd::{File, Violation, tree};

const NUMBER: Kind = ("BigIntegerInstantiation", 3);
const TO_ARRAY: Kind = ("OptimizableToArrayCall", 3);

pub(super) fn array_sizes(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let Some((_, "toArray", [argument])) = tree::called(file, id) else {
            continue;
        };
        let Data::NewArray { dimensions, .. } = tree::stripped(file, *argument) else {
            continue;
        };
        if dimensions.iter().any(|size| !is_zero(file, *size))
            && file.types().matches(id, "java.util.Collection#toArray(_)")
        {
            let message = "This call to Collection.toArray() may be optimizable";
            report(file, found, TO_ARRAY, tree::location(file, id), message);
        }
    }
}

pub(super) fn known_numbers(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::NewClass { ty, args, .. } = &node.data else {
            continue;
        };
        let ([argument], Some("BigInteger" | "BigDecimal")) =
            (args.as_slice(), tree::simple_name(file, *ty))
        else {
            continue;
        };
        let types = file.types();
        let Some(folded) = types.constant(tree::strip(file, *argument)) else {
            continue;
        };
        let is_known = if types.is_a(id, "java.math.BigInteger") {
            matches!(&folded.value, Constant::Text(text) if matches!(&**text, "0" | "1" | "2" | "10"))
        } else {
            types.is_a(id, "java.math.BigDecimal") && is_known_decimal(&folded.value)
        };
        if is_known {
            let message = "Don't create instances of already existing BigInteger and BigDecimal (ZERO, ONE, TEN)";
            report(file, found, NUMBER, tree::location(file, id), message);
        }
    }
}

fn is_known_decimal(value: &Constant) -> bool {
    let is_known = |number: i64| matches!(number, 0 | 1 | 2 | 10);
    match value {
        Constant::Text(text) => matches!(&**text, "0" | "0." | "1" | "2" | "10"),
        Constant::Char(value) => (u16::from(b'0')..=u16::from(b'2')).contains(value),
        Constant::Byte(value) => is_known(i64::from(*value)),
        Constant::Short(value) => is_known(i64::from(*value)),
        Constant::Int(value) => is_known(i64::from(*value)),
        Constant::Long(value) => is_known(*value),
        _ => false,
    }
}
