use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::integer_node::integer_part;
use crate::kind::Kind;
use crate::source::is_space;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Int, Kind::Float],
    autocorrect: true,
    make: |cx| Box::new(NumericLiterals(AllowedPatterns::whole(cx))),
    ..CopDef::new("Style/NumericLiterals")
};

const MESSAGE: &str =
    "Use underscores(_) as thousands separator and separate every 3 digits with them.";

crate::regexes! {
    FOUR_DIGITS = r"\d{4}";
    SHORT_GROUP = r"_\d{1,2}_";
    STRICT_SHORT_GROUP = r"_\d{1,2}(_|$)";
}

struct NumericLiterals(AllowedPatterns);

fn is_badly_grouped(cx: &Cx<'_>, digits: &str) -> bool {
    let short_group = if cx.config.truthy("Strict") {
        &STRICT_SHORT_GROUP
    } else {
        &SHORT_GROUP
    };
    digits.bytes().all(|b| b.is_ascii_digit())
        || FOUR_DIGITS.is_match(digits)
        || short_group.is_match(digits)
}

fn grouped(source: &str) -> String {
    let source: String = source.chars().filter(|c| !is_space(*c)).collect();
    let end = source.find(['e', 'E', '.']).unwrap_or(source.len());
    let (integer, rest) = source.split_at(end);
    let mut out = String::new();
    if integer.starts_with('-') {
        out.push('-');
    }
    let digits: Vec<_> = integer.chars().filter(char::is_ascii_digit).collect();
    for (index, digit) in digits.iter().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('_');
        }
        out.push(*digit);
    }
    out + rest
}

impl<'a> Cop<'a> for NumericLiterals {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let digits = integer_part(node);
        if digits.starts_with('0')
            || cx
                .config
                .strings("AllowedNumbers")
                .iter()
                .any(|number| number == digits)
            || self.0.matches(cx, digits)
            || cx
                .config
                .int("MinDigits")
                .is_some_and(|min| signed(digits.len()) < min)
            || !is_badly_grouped(cx, digits)
        {
            return;
        }
        cx.add(node, MESSAGE, |fix| {
            fix.replace(node, grouped(node.source()));
        });
    }
}
