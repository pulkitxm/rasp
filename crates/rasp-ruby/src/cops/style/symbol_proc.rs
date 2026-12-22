use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::comments_help::is_allowed_by_comments;
use crate::cops::shared::pattern_matching_help::is_in_pattern;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::{Side, Space, with_surrounding_comma, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    make: |cx| {
        Box::new(SymbolProc {
            allowed: AllowedPatterns::new(cx),
        })
    },
    ..CopDef::new("Style/SymbolProc")
};

struct SymbolProc {
    allowed: AllowedPatterns,
}

fn called_method(node: Node<'_>) -> Option<&str> {
    let variable = match node.kind() {
        Kind::Block => {
            let args = node.args_node()?;
            args.node(0)
                .filter(|arg| args.child_count() == 1 && arg.is(Kind::Arg))?
                .sym(0)?
        }
        Kind::Numblock if node.child(1).int() == Some(1) => "_1",
        Kind::Itblock => "it",
        _ => return None,
    };
    let body = node.node(2)?;
    let receiver = body.receiver()?;
    let is_symbol_proc = body.is(Kind::Send)
        && body.child_count() == 2
        && receiver.is(Kind::Lvar)
        && receiver.child(0) == Child::Sym(variable);
    is_symbol_proc.then(|| body.method_name())
}

fn is_lambda_or_proc(send: Node<'_>) -> bool {
    let is_new_proc = send.is(Kind::Send)
        && send.is_method("new")
        && !send.has_arguments()
        && send
            .receiver()
            .is_some_and(|receiver| receiver.is_global_const("Proc"));
    is_new_proc || send.is_method_in(&["lambda", "proc"])
}

fn is_unsafe_receiver(send: Node<'_>) -> bool {
    send.receiver()
        .is_some_and(|receiver| match receiver.kind() {
            Kind::Hash => send.is_method_in(&["reject", "select"]),
            Kind::Array => send.is_method_in(&["min", "max"]),
            _ => false,
        })
}

fn is_destructuring(node: Node<'_>) -> bool {
    node.args_node()
        .is_some_and(|args| args.source().contains(','))
}

impl SymbolProc {
    fn is_allowed<'a>(&self, cx: &Cx<'a>, node: Node<'a>, send: Node<'a>) -> bool {
        let method = send.method_name();
        (cx.all.active_support_extensions_enabled() && is_lambda_or_proc(send))
            || is_in_pattern(node)
            || is_unsafe_receiver(send)
            || is_allowed_method(cx.config, method)
            || self.allowed.matches(cx, method)
            || (cx.config.truthy("AllowMethodsWithArguments") && send.has_arguments())
            || is_destructuring(node)
            || is_allowed_by_comments(cx, node)
    }
}

fn check_lambda_literal<'a>(cx: &Cx<'a>, node: Node<'a>, method: &str) {
    let replacement = format!("lambda(&:{method})");
    let original = if node.is_single_line() {
        format!("`{}`", node.source())
    } else {
        "a lambda literal with a block".to_owned()
    };
    let message = format!("Use `{replacement}` instead of {original}.");
    cx.add(node, message, |fix| fix.replace(node, &replacement));
}

fn check_block<'a>(cx: &Cx<'a>, send: Node<'a>, method: &str, block: Range<'a>) {
    let message = format!(
        "Pass `&:{method}` as an argument to `{}` instead of a block.",
        send.method_name()
    );
    cx.add(block, message, |fix| {
        let with_space =
            |begin: usize| with_surrounding_space(block.with_begin(begin), Space::LEFT);
        if let Some(last) = send.last_argument() {
            let argument = with_surrounding_comma(last, Side::Right);
            let comma = if argument.source().ends_with(',') {
                ""
            } else {
                ","
            };
            fix.insert_after(argument, format!("{comma} &:{method}"));
            fix.remove(with_space(block.begin_pos()));
        } else {
            let parenthesis = send.loc_begin().filter(|_| send.is_parenthesized());
            let begin = parenthesis.unwrap_or(block).begin_pos();
            fix.replace(with_space(begin), format!("(&:{method})"));
        }
    });
}

impl<'a> Cop<'a> for SymbolProc {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(method), Some(send)) = (called_method(node), node.send_node()) else {
            return;
        };
        let is_dispatch = send.is_any(&[Kind::Send, Kind::Csend, Kind::Super, Kind::Zsuper]);
        if !is_dispatch || self.is_allowed(cx, node, send) {
            return;
        }
        if send.is_lambda_literal() {
            check_lambda_literal(cx, node, method);
        } else if let (Some(open), Some(close)) = (node.loc_begin(), node.loc_end()) {
            check_block(cx, send, method, open.join(close));
        }
    }
}
