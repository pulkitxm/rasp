use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend],
    make: |_| Box::new(SafeNavigationChainLength),
    ..CopDef::new("Style/SafeNavigationChainLength")
};

struct SafeNavigationChainLength;

impl<'a> Cop<'a> for SafeNavigationChainLength {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let chain: Vec<_> = node
            .ancestors()
            .take_while(|ancestor| ancestor.is(Kind::Csend))
            .collect();
        let max = cx.config.int("Max").unwrap_or(2);
        if let Some(last) = chain.last().filter(|_| signed(chain.len()) >= max) {
            let message = format!("Avoid safe navigation chains longer than {max} calls.");
            cx.offense(*last, message);
        }
    }
}
