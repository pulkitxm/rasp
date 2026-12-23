use crate::ast::Node;
use crate::config::inspect_sym;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{INCLUDES, Language, SHARED_GROUPS};
use crate::cops::rspec::literal::single_quoted;
use crate::kind::Kind;
use crate::util::{inspect, str_text};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(SharedExamples),
    ..CopDef::new("RSpec/SharedExamples")
};

struct SharedExamples;

crate::regexes! {
    PLAIN_SYMBOL = r"\A[a-zA-Z_]\w*[!?]?\z";
}

fn symbol_for(title: &str) -> String {
    let name = title.to_lowercase().replace(' ', "_");
    if PLAIN_SYMBOL.is_match(&name) {
        format!(":{name}")
    } else {
        format!(":{}", inspect(&name))
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_rspec_call(node, SHARED_GROUPS) && !language.is_own_call(node, INCLUDES) {
        return None;
    }
    let title = node.first_argument()?;
    let wants_symbols = cx.is_style("symbol");
    let (preferred, current, purpose) = if wants_symbols && title.is(Kind::Str) {
        let text = str_text(title);
        (symbol_for(&text), inspect(&text), "symbolize")
    } else if !wants_symbols && title.is(Kind::Sym) {
        let name = title.sym(0)?;
        (
            single_quoted(&name.replace('_', " ")),
            inspect_sym(name),
            "titleize",
        )
    } else {
        return None;
    };
    let message = format!("Prefer {preferred} over `{current}` to {purpose} shared examples.");
    cx.add(title, message, |fix| fix.replace(title, preferred));
    Some(())
}

impl<'a> Cop<'a> for SharedExamples {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
