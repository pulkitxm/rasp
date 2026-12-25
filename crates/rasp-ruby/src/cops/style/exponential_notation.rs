use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Float],
    make: |_| Box::new(ExponentialNotation),
    ..CopDef::new("Style/ExponentialNotation")
};

struct ExponentialNotation;

crate::regexes! {
    SCIENTIFIC = r"^-?[1-9](\.\d*[0-9])?$";
    EXPONENT = r"^-?\d+$";
    NOT_ENGINEERING = r"^-?(\d{4}|0\d|0.0)";
    INTEGRAL = r"^-?[1-9](\d*[1-9])?$";
}

fn is_engineering(mantissa: &str, exponent: &str) -> bool {
    EXPONENT.is_match(exponent)
        && exponent.parse::<i64>().is_ok_and(|value| value % 3 == 0)
        && !NOT_ENGINEERING.is_match(mantissa)
}

impl<'a> Cop<'a> for ExponentialNotation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((mantissa, exponent)) = node.source().split_once('e') else {
            return;
        };
        let (is_correct, message) = match cx.style() {
            "scientific" => (
                SCIENTIFIC.is_match(mantissa),
                "Use a mantissa >= 1 and < 10.",
            ),
            "engineering" => (
                is_engineering(mantissa, exponent),
                "Use an exponent divisible by 3 and a mantissa >= 0.1 and < 1000.",
            ),
            _ => (
                INTEGRAL.is_match(mantissa),
                "Use an integer as mantissa, without trailing zero.",
            ),
        };
        if !is_correct {
            cx.offense(node, message);
        }
    }
}
