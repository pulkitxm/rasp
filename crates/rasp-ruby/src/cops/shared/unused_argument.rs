use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Side, Space, with_surrounding_comma, with_surrounding_space};
use crate::variables::{Variable, Variables};

fn correct<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    match node.kind() {
        Kind::Kwarg | Kind::Kwoptarg => {}
        Kind::Blockarg => {
            let range = with_surrounding_space(node, Space::LEFT);
            fix.remove(with_surrounding_comma(range, Side::Left));
        }
        kind => {
            let name = if kind == Kind::Optarg {
                node.sym(0).unwrap_or_default()
            } else {
                node.source().trim_start_matches('*')
            };
            if let Some(range) = node.loc_name() {
                fix.replace(range, format!("_{name}"));
            }
        }
    }
}

pub fn check_unused_arguments<'a>(
    cx: &Cx<'a>,
    is_checked: impl Fn(&Variables<'a>, &Variable<'a>) -> bool,
    message: impl Fn(&Variables<'a>, &Variable<'a>) -> String,
) {
    let variables = cx.variables();
    for variable in variables
        .left
        .iter()
        .flat_map(|&scope| variables.of_scope(scope))
    {
        if variable.should_be_unused()
            || variable.is_referenced()
            || !is_checked(variables, variable)
        {
            continue;
        }
        if let Some(name) = variable.declaration.loc_name() {
            cx.add(name, message(variables, variable), |fix| {
                correct(fix, variable.declaration);
            });
        }
    }
}
