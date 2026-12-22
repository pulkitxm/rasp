use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(CharacterLiteral),
    ..CopDef::new("Style/CharacterLiteral")
};

const MESSAGE: &str = "Do not use the character literal - use string literal instead.";

struct CharacterLiteral;

impl<'a> Cop<'a> for CharacterLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Regexp) {
            cx.ignore_node(node);
            return;
        }
        if !node.is_character_literal() || cx.is_part_of_ignored_node(node) {
            return;
        }
        let text = node.source().get(1..).unwrap_or_default();
        let length = text.char_len();
        if (1..=2).contains(&length) {
            cx.add(node, MESSAGE, |fix| {
                let quote = if length == 2 || text == "'" {
                    '"'
                } else {
                    '\''
                };
                fix.replace(node, format!("{quote}{text}{quote}"));
            });
        }
    }
}
