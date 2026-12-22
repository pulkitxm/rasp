use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::percent_array::{
    check_bracketed_array, check_percent_array, interpolated_string_literal, is_bracketed_array_of,
};
use crate::kind::Kind;
use crate::util::to_string_literal;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    min_ruby: 20,
    autocorrect: true,
    make: |_| Box::new(SymbolArray),
    ..CopDef::new("Style/SymbolArray")
};

struct SymbolArray;

const DELIMITERS: [char; 4] = ['[', ']', '(', ')'];

const SPECIAL_GVARS: &[&str] = &[
    "$!", "$\"", "$$", "$&", "$'", "$*", "$+", "$,", "$/", "$;", "$:", "$.", "$<", "$=", "$>",
    "$?", "$@", "$\\", "$_", "$`", "$~", "$0", "$-0", "$-F", "$-I", "$-K", "$-W", "$-a", "$-d",
    "$-i", "$-l", "$-p", "$-v", "$-w",
];

const REDEFINABLE_OPERATORS: &[&str] = &[
    "|", "^", "&", "<=>", "==", "===", "=~", ">", ">=", "<", "<=", "<<", ">>", "+", "-", "*", "/",
    "%", "**", "~", "+@", "-@", "[]", "[]=", "`", "!", "!=", "!~",
];

crate::regexes! {
    DELIMITER_PAIRS = r"(\[[^\s\[\]]*\])|(\([^\s()]*\))";
    PLAIN = r"\A(?:[a-zA-Z_]\w*[!?]?|@@?[a-zA-Z_]\w*|\$[1-9]\d*|\$[a-zA-Z_]\w*)\z";
}

fn is_complex_content(node: Node<'_>) -> bool {
    for symbol in node.child_nodes() {
        if ["[", "]", "(", ")"].contains(&symbol.source()) {
            return false;
        }
        let content = symbol.sym(0).map_or_else(
            || symbol.child_nodes().map(Node::source).collect(),
            ToOwned::to_owned,
        );
        if content.contains(' ')
            || (content.contains(DELIMITERS)
                && DELIMITER_PAIRS
                    .replace_all(&content, |_| String::new())
                    .contains(DELIMITERS))
        {
            return true;
        }
    }
    false
}

fn is_unquoted(name: &str) -> bool {
    PLAIN.is_match(name) || SPECIAL_GVARS.contains(&name) || REDEFINABLE_OPERATORS.contains(&name)
}

fn literal(symbol: Node<'_>) -> String {
    match symbol.sym(0) {
        Some(name) if is_unquoted(name) => format!(":{name}"),
        Some(name) => format!(":{}", to_string_literal(name)),
        None => format!(":{}", interpolated_string_literal(symbol)),
    }
}

impl<'a> Cop<'a> for SymbolArray {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_bracketed_array_of(Kind::Sym, node) {
            if !is_complex_content(node) {
                let message = "Use `%i` or `%I` for an array of symbols.";
                check_bracketed_array(cx, node, 'i', message);
            }
        } else if node.is_percent_literal_of("iI") {
            check_percent_array(cx, node, is_complex_content(node), "symbols", literal);
        }
    }
}
