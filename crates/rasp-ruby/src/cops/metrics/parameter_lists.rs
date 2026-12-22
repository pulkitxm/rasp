use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Args, Kind::Def],
    make: |cx| {
        Box::new(ParameterLists {
            max: cx.config.int("Max"),
            max_optional: cx.config.int("MaxOptionalParameters"),
            count_keywords: cx.config.truthy("CountKeywordArgs"),
        })
    },
    ..CopDef::new("Metrics/ParameterLists")
};

crate::patterns! {
    STRUCT_OR_DATA_BLOCK = r"
        (block
          {
            (send (const {nil? cbase} :Struct) :new ...)
            (send (const {nil? cbase} :Data) :define ...)
          }
          (args) ...)";
}

struct ParameterLists {
    max: Option<i64>,
    max_optional: Option<i64>,
    count_keywords: bool,
}

impl ParameterLists {
    fn check_optional<'a>(&self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let count = arguments.iter().filter(|a| a.is(Kind::Optarg)).count();
        match self.max_optional {
            Some(max) if signed(count) > max => {
                let message = format!("Method has too many optional parameters. [{count}/{max}]");
                cx.offense(node, message);
            }
            Some(_) => {}
            None => cx.abort(),
        }
    }

    fn is_counted(&self, argument: Node<'_>) -> bool {
        !argument.is(Kind::Blockarg)
            && (self.count_keywords || !argument.is_any(&[Kind::Kwoptarg, Kind::Kwarg]))
    }
}

impl<'a> Cop<'a> for ParameterLists {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is(Kind::Args) {
            self.check_optional(node, cx);
            return;
        }
        let Some(parent) = node.parent() else {
            return;
        };
        if parent.is_method("initialize")
            && parent
                .parent()
                .is_some_and(|block| STRUCT_OR_DATA_BLOCK.matches(block))
        {
            return;
        }
        let count = node.child_nodes().filter(|a| self.is_counted(*a)).count();
        match self.max {
            Some(max) if signed(count) > max && !parent.is_lambda_or_proc() => {
                cx.offense(
                    node,
                    format!("Avoid parameter lists longer than {max} parameters. [{count}/{max}]"),
                );
            }
            Some(_) => {}
            None => cx.abort(),
        }
    }
}
