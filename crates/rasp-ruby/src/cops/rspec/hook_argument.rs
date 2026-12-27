use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{arguments_range, only_argument};
use crate::cops::rspec::language::{HOOKS, Language};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock, Kind::Itblock],
    autocorrect: true,
    make: |_| Box::new(HookArgument),
    ..CopDef::new("RSpec/HookArgument")
};

struct HookArgument;

fn message(style: &str, scope: Option<&str>) -> String {
    match scope {
        Some(scope) if style == "implicit" => {
            format!("Omit the default `:{scope}` argument for RSpec hooks.")
        }
        _ => format!("Use `:{style}` for RSpec hooks."),
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node
        .send_node()
        .filter(|call| call.is(Kind::Send) && Language::of(cx).has(call.method_name(), HOOKS))?;
    let style = cx.style();
    let scope = if call.has_arguments() {
        let scope = only_argument(call)
            .filter(|scope| scope.is(Kind::Sym))?
            .sym(0);
        Some(scope.filter(|scope| matches!(*scope, "each" | "example"))?)
    } else {
        None
    };
    if scope.unwrap_or("implicit") == style {
        return None;
    }
    let place = if scope.is_some() {
        call.range()
    } else {
        call.loc_selector()?
    };
    let arguments = arguments_range(call)?;
    cx.add(place, message(style, scope), |fix| {
        if style == "implicit" {
            let is_before_word = cx
                .src
                .slice(arguments.end_pos(), node.end_pos())
                .starts_with('d');
            fix.replace(arguments, if is_before_word { " " } else { "" });
        } else {
            fix.replace(arguments, format!("(:{style})"));
        }
    });
    Some(())
}

impl<'a> Cop<'a> for HookArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
