use crate::ast::Node;
use crate::ast::{Child, int_text};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    make: |_| Box::new(RedundantArgument),
    ..CopDef::new("Style/RedundantArgument")
};

struct RedundantArgument;

fn inspected_argument(argument: Node<'_>) -> Option<String> {
    Some(match (argument.kind(), argument.child(0)) {
        (Kind::Sym, Child::Sym(name)) => Value::Sym(name.to_owned()).inspect(),
        (Kind::Str, value @ Child::Str(_)) => Value::Str(value.str()?.to_owned()).inspect(),
        (Kind::Int, Child::Int(number)) => int_text(number),
        (Kind::Float, value @ Child::Float(_)) => Value::Float(value.float()?).inspect(),
        (Kind::Dstr, _) => Value::Str(argument.dstr_value()?).inspect(),
        (Kind::Xstr, Child::Node(content)) => content.source().to_owned(),
        (Kind::Rational | Kind::Complex, _) => return None,
        _ => argument.source().to_owned(),
    })
}

impl<'a> Cop<'a> for RedundantArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let method = node.method_name();
        let Some(default) = cx
            .config
            .map("Methods")
            .and_then(|methods| methods.get(method))
        else {
            return;
        };
        let [argument] = node.arguments()[..] else {
            return;
        };
        if (node.receiver().is_none() && !matches!(method, "exit" | "exit!"))
            || inspected_argument(argument) != Some(default.inspect())
        {
            return;
        }
        let range = match (node.loc_begin(), node.loc_end()) {
            (Some(open), Some(close)) if node.is_parenthesized() => open.join(close),
            _ => with_surrounding_space(argument, Space::BOTH.no_newlines()),
        };
        let message = format!(
            "Argument {} is redundant because it is implied by default.",
            argument.source()
        );
        cx.add(range, message, |fix| fix.remove(range));
    }
}
