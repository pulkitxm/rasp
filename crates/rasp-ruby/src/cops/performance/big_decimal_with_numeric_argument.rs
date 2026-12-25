use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["BigDecimal", "to_d"],
    min_ruby: 31,
    autocorrect: true,
    make: |_| Box::new(BigDecimalWithNumericArgument),
    ..CopDef::new("Performance/BigDecimalWithNumericArgument")
};

struct BigDecimalWithNumericArgument;

const EXACT_DIGITS: usize = 15;

fn is_digits(node: Node<'_>) -> bool {
    node.is(Kind::Str)
        && node.str_value().is_some_and(|text| {
            !text.is_empty() && text.chars().all(|digit| digit.is_ascii_digit())
        })
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let is_conversion = node.is_method("to_d");
    let number = if is_conversion {
        node.receiver()?
    } else if node.receiver().is_none() {
        node.first_argument()?
    } else {
        return None;
    };
    if number.is(Kind::Float) {
        let message = "Convert float literal to string and pass it to `BigDecimal`.";
        let digits = number.source().chars().filter(char::is_ascii_digit).count();
        let is_rounded =
            digits > EXACT_DIGITS || node.arguments().len() > usize::from(!is_conversion);
        cx.add(number, message, |fix| {
            if cx.keeps_code() && is_rounded {
                return;
            }
            if is_conversion {
                let mut arguments = format!("'{}'", number.source());
                for argument in node.arguments() {
                    arguments.push_str(", ");
                    arguments.push_str(argument.source());
                }
                fix.replace(node, format!("BigDecimal({arguments})"));
            } else {
                fix.wrap(number, "'", "'");
            }
        });
    } else if is_digits(number) {
        let digits = number.str_value()?;
        let message = "Convert string literal to integer and pass it to `BigDecimal`.";
        let is_octal = digits.len() > 1 && digits.starts_with('0');
        cx.add(number, message, |fix| {
            if cx.keeps_code() && is_octal {
                return;
            }
            if is_conversion {
                fix.replace(node, format!("{digits}.to_d"));
            } else {
                fix.replace(number, digits);
            }
        });
    }
    Some(())
}

impl<'a> Cop<'a> for BigDecimalWithNumericArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
