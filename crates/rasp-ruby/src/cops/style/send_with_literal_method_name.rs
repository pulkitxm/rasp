use crate::ast::Child;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::reparse::is_correction;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["public_send", "send", "__send__"],
    autocorrect: true,
    incompatible: &["Layout/MultilineMethodArgumentLineBreaks"],
    make: |_| Box::new(SendWithLiteralMethodName),
    ..CopDef::new("Style/SendWithLiteralMethodName")
};

crate::regexes! {
    METHOD_NAME = r"\A[a-zA-Z_][a-zA-Z0-9_]*[!?]?\z";
}

const RESERVED_WORDS: &[&str] = &[
    "BEGIN", "END", "alias", "and", "begin", "break", "case", "class", "def", "defined?", "do",
    "else", "elsif", "end", "ensure", "false", "for", "if", "in", "module", "next", "nil", "not",
    "or", "redo", "rescue", "retry", "return", "self", "super", "then", "true", "undef", "unless",
    "until", "when", "while", "yield",
];

struct SendWithLiteralMethodName;

fn correct<'a>(fix: &mut Corrector<'a>, node: Node<'a>, selector: Range<'a>, name: &str) {
    let arguments = node.arguments();
    if let [first, second, ..] = arguments[..] {
        fix.replace(selector, name);
        fix.remove(first.range().begin().join(second.range().begin()));
    } else {
        fix.replace(selector.join(node.range().end()), name);
    }
}

fn is_always_safe(node: Node<'_>) -> bool {
    (node.is_dot() || node.is_safe_navigation())
        && (node.is_parenthesized() || node.child_count() == 3)
}

fn is_call_kept(corrected: Node<'_>, begin: usize, node: Node<'_>, name: &str) -> bool {
    corrected.each_node().any(|found| {
        found.is_call()
            && found.begin_pos() == begin
            && found.is_method(name)
            && found.child_count() + 1 == node.child_count()
    })
}

impl<'a> Cop<'a> for SendWithLiteralMethodName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.config.truthy("AllowSend") && !node.is_method("public_send") {
            return;
        }
        let (Some(argument), Some(selector)) = (node.first_argument(), node.loc_selector()) else {
            return;
        };
        let name = match argument.child(0) {
            Child::Sym(name) if argument.is(Kind::Sym) && !RESERVED_WORDS.contains(&name) => name,
            name if argument.is(Kind::Str) => name.str().unwrap_or_default(),
            _ => return,
        };
        if !METHOD_NAME.is_match(name) {
            return;
        }
        let range = selector.join(node.range().end());
        let message = format!("Use `{name}` method call directly instead.");
        cx.add(range, message, |fix| {
            let is_safe = is_always_safe(node)
                || is_correction(
                    cx,
                    |fix| correct(fix, node, selector, name),
                    |corrected, _, moved| {
                        is_call_kept(corrected, moved(node.begin_pos()), node, name)
                    },
                );
            if is_safe {
                correct(fix, node, selector, name);
            }
        });
    }
}
