use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::surrounding_space::{Brackets, correct_space};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["[]", "[]="],
    autocorrect: true,
    make: |_| Box::new(SpaceInsideReferenceBrackets),
    ..CopDef::new("Layout/SpaceInsideReferenceBrackets")
};

struct SpaceInsideReferenceBrackets;

fn closing_bracket(tokens: &[Token]) -> Option<usize> {
    let mut depth = 0_usize;
    tokens.iter().position(|token| {
        if token.is_left_bracket() {
            depth += 1;
        } else if token.is_right_bracket() {
            depth = depth.saturating_sub(1);
            return depth == 0;
        }
        false
    })
}

impl<'a> Cop<'a> for SpaceInsideReferenceBrackets {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let tokens = cx.tokens_within(node);
        let start = node.loc_selector().and_then(|selector| {
            tokens.iter().position(|token| {
                token.is_left_ref_bracket() && token.begin as usize == selector.begin_pos()
            })
        });
        let Some(tokens) = start.map(|start| &tokens[start..]) else {
            return;
        };
        let Some(length) = closing_bracket(tokens) else {
            return;
        };
        let (left, right) = (&tokens[0], &tokens[length]);
        let empty_style = cx.config.str("EnforcedStyleForEmptyBrackets");
        let empty_style = empty_style.filter(|_| length == 1);
        let brackets = Brackets {
            cx,
            node,
            place: "reference brackets",
            fix: |fix: &mut Corrector<'a>| correct_space(cx, fix, empty_style, left, right),
        };
        if let Some(style) = empty_style {
            brackets.check_empty(style, left, right);
        } else if node.is_single_line() {
            brackets.check(left, right);
        }
    }
}
