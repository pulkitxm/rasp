use std::fmt::Write as _;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::unused_argument::check_unused_arguments;
use crate::kind::Kind;
use crate::variables::{Variable, Variables};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    incompatible: &["Style/ExplicitBlockArgument"],
    make: |_| Box::new(UnusedMethodArgument),
    ..CopDef::new("Lint/UnusedMethodArgument")
};

struct UnusedMethodArgument;

fn is_not_implemented(cx: &Cx<'_>, body: Node<'_>) -> bool {
    let is_allowed_class = || {
        body.node(2)
            .filter(|class| class.is(Kind::Const))
            .and_then(Node::const_name)
            .is_some_and(|name| {
                cx.config
                    .strings("NotImplementedExceptions")
                    .contains(&name)
            })
    };
    body.is(Kind::Send)
        && body.receiver().is_none()
        && (body.is_method("fail") || (body.is_method("raise") && is_allowed_class()))
}

fn is_ignored_method(cx: &Cx<'_>, body: Option<Node<'_>>) -> bool {
    match body {
        None => cx.config.truthy("IgnoreEmptyMethods"),
        Some(body) => {
            cx.config.truthy("IgnoreNotImplementedMethods") && is_not_implemented(cx, body)
        }
    }
}

fn message(variables: &Variables<'_>, variable: &Variable<'_>) -> String {
    let name = variable.name;
    let mut message = format!("Unused method argument - `{name}`.");
    if !variable.is_keyword_argument() {
        _ = write!(
            message,
            " If it's necessary, use `_` or `_{name}` as an argument name to indicate that it won't be used. If it's unnecessary, remove it."
        );
    }
    let is_any_used = variables
        .of_scope(variable.scope)
        .any(|other| variables.is_method_argument(other) && other.is_referenced());
    if !is_any_used {
        let method = variables.scopes[variable.scope].node.method_name();
        _ = write!(
            message,
            " You can also write as `{method}(*)` if you want the method to accept any arguments but don't care about them."
        );
    }
    message
}

impl<'a> Cop<'a> for UnusedMethodArgument {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let is_checked = |variables: &Variables<'a>, variable: &Variable<'a>| {
            let body = variables.scopes[variable.scope].node.body();
            let is_block_with_yield = || {
                variable.declaration.is(Kind::Blockarg)
                    && body.is_some_and(|body| body.each_node().any(|n| n.is(Kind::Yield)))
            };
            variables.is_method_argument(variable)
                && !(variable.is_keyword_argument()
                    && cx.config.truthy("AllowUnusedKeywordArguments"))
                && !is_ignored_method(cx, body)
                && !is_block_with_yield()
        };
        check_unused_arguments(cx, is_checked, message);
    }
}
