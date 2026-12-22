use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(UnderscorePrefixedVariableName),
    ..CopDef::new("Lint/UnderscorePrefixedVariableName")
};

struct UnderscorePrefixedVariableName;

impl<'a> Cop<'a> for UnderscorePrefixedVariableName {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let variables = cx.variables();
        let scopes = variables.left.iter();
        for variable in scopes.flat_map(|&scope| variables.of_scope(scope)) {
            let is_implicit = |node: &Node<'_>| node.is_any(&[Kind::Zsuper, Kind::Send]);
            if !variable.should_be_unused()
                || variable.references.iter().all(is_implicit)
                || (variables.is_block_argument(variable)
                    && variable.is_keyword_argument()
                    && cx.config.truthy("AllowKeywordBlockArguments"))
            {
                continue;
            }
            let node = variable.declaration;
            let name = if node.is(Kind::MatchWithLvasgn) {
                node.node(0).map(Node::range)
            } else {
                node.loc_name()
            };
            if let Some(name) = name {
                cx.offense(name, "Do not use prefix `_` for a variable that is used.");
            }
        }
    }
}
