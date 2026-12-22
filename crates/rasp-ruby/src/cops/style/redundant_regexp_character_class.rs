use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_tree::{Class, Expression, RegexpTree};
use crate::kind::Kind;
use crate::source::is_space;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(RedundantRegexpCharacterClass),
    ..CopDef::new("Style/RedundantRegexpCharacterClass")
};

struct RedundantRegexpCharacterClass;

fn redundant_class_length(node: Node<'_>, class: Expression<'_>) -> Option<usize> {
    let element = class
        .only_child()
        .filter(|_| class.class().is_set() && !class.is_negative())
        .filter(|element| !element.class().is_set() && element.class() != Class::Posix)?;
    let text = element.text();
    let is_codepoint_list = text.starts_with(r"\u{") && text.contains(is_space);
    let is_backreference =
        matches!(*text.as_bytes(), [b'\\', digit] if matches!(digit, b'1'..=b'9'));
    let is_required = is_codepoint_list
        || is_backreference
        || (node.has_regexp_option("x") && text.contains(is_space))
        || text == r"\b"
        || matches!(
            text,
            "." | "*" | "+" | "?" | "{" | "}" | "(" | ")" | "|" | "$"
        );
    (!is_required).then(|| text.chars().count() + 2 + class.decorations_before_quantifier())
}

fn without_brackets(source: &str) -> String {
    let mut chars = source.chars();
    chars.next();
    chars.next_back();
    if source == "[#]" {
        r"\#".to_owned()
    } else {
        chars.collect()
    }
}

impl<'a> Cop<'a> for RedundantRegexpCharacterClass {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(tree)) = (node.loc_begin(), RegexpTree::of(node)) else {
            return;
        };
        for class in tree.expressions() {
            let Some(length) = redundant_class_length(node, class) else {
                continue;
            };
            let start = begin.end_pos() + class.start();
            if start + length > cx.src.len() {
                cx.abort();
                return;
            }
            let range = cx.range(start, start + length);
            let element = without_brackets(range.source());
            let message = format!(
                "Redundant single-element character class, `{}` can be replaced with `{element}`.",
                range.source()
            );
            let is_exact = !class.is_misplaced() && class.decorations_before_quantifier() == 0;
            cx.add(range, message, |fix| {
                if is_exact {
                    fix.replace(range, element.as_str());
                }
            });
        }
    }
}
