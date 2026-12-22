use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::unused_argument::check_unused_arguments;
use crate::variables::{Variable, Variables};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(UnusedBlockArgument),
    ..CopDef::new("Lint/UnusedBlockArgument")
};

struct UnusedBlockArgument;

fn underscore_message(name: &str) -> String {
    format!(
        "If it's necessary, use `_` or `_{name}` as an argument name to indicate that it won't be used."
    )
}

fn message(variables: &Variables<'_>, variable: &Variable<'_>) -> String {
    let name = variable.name;
    if variable.is_explicit_block_local() {
        return format!("Unused block local variable - `{name}`.");
    }
    let block = variables.scopes[variable.scope].node;
    let arguments: Vec<_> = variables
        .of_scope(variable.scope)
        .filter(|other| variables.is_block_argument(other))
        .collect();
    let is_none_used = !arguments.iter().any(|argument| argument.is_referenced());
    let is_method_definition = block
        .send_node()
        .is_some_and(|send| send.sym(1) == Some("define_method"));
    let advice = if block.is_lambda() {
        let proc = if is_none_used {
            " Also consider using a proc without arguments instead of a lambda if you want it to accept any arguments but don't care about them."
        } else {
            ""
        };
        underscore_message(name) + proc
    } else if !is_none_used || is_method_definition {
        underscore_message(name)
    } else if arguments.len() > 1 {
        "You can omit all the arguments if you don't care about them.".to_owned()
    } else {
        "You can omit the argument if you don't care about it.".to_owned()
    };
    format!("Unused block argument - `{name}`. {advice}")
}

impl<'a> Cop<'a> for UnusedBlockArgument {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let is_checked = |variables: &Variables<'a>, variable: &Variable<'a>| {
            let block = variables.scopes[variable.scope].node;
            variables.is_block_argument(variable)
                && !(cx.config.truthy("IgnoreEmptyBlocks") && block.body().is_none())
                && !(variable.is_keyword_argument()
                    && cx.config.truthy("AllowUnusedKeywordArguments"))
                && !(variable.is_explicit_block_local() && !variable.assignments.is_empty())
        };
        check_unused_arguments(cx, is_checked, message);
    }
}
