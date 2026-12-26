use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["eval", "class_eval", "module_eval", "instance_eval"],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(EvalWithLocation),
    ..CopDef::new("Style/EvalWithLocation")
};

struct EvalWithLocation;

const MSG_EVAL: &str = "Pass a binding, `__FILE__`, and `__LINE__` to `eval`.";

fn is_line_keyword(node: Node<'_>) -> bool {
    node.is(Kind::Int) && node.source() == "__LINE__"
}

fn line_difference(line: Node<'_>, code: Node<'_>) -> i64 {
    let first_line = code
        .loc(LocKey::HeredocBody)
        .map_or_else(|| code.first_line(), Range::first_line);
    signed(first_line) - signed(line.first_line())
}

fn expected_line(difference: i64) -> String {
    match difference {
        0 => "__LINE__".to_owned(),
        1.. => format!("__LINE__ + {difference}"),
        _ => format!("__LINE__ - {}", difference.abs()),
    }
}

fn is_line_with_offset(node: Node<'_>, difference: i64) -> bool {
    let sign = if difference > 0 { "+" } else { "-" };
    let is_offset =
        |n: Node<'_>| n.is(Kind::Int) && n.child(0).int() == Some(i128::from(difference.abs()));
    node.is(Kind::Send)
        && node.child_count() == 3
        && node.is_method(sign)
        && node
            .receiver()
            .zip(node.first_argument())
            .is_some_and(|(left, right)| {
                (is_line_keyword(left) && is_offset(right))
                    || (is_offset(left) && is_line_keyword(right))
            })
}

fn check_file<'a>(cx: &Cx<'a>, node: Node<'a>, file: Node<'a>) {
    let actual = file.source();
    if !(file.is(Kind::Str) && actual == "__FILE__") {
        let method = node.method_name();
        let message =
            format!("Incorrect file for `{method}`; use `__FILE__` instead of `{actual}`.");
        cx.add(file, message, |fix| fix.replace(file, "__FILE__"));
    }
}

fn check_line<'a>(cx: &Cx<'a>, node: Node<'a>, line: Node<'a>, code: Node<'a>) {
    if line.kind().is_variable() || (line.is(Kind::Send) && !line.is_method("+")) {
        return;
    }
    let difference = line_difference(line, code);
    let is_correct = if difference == 0 {
        is_line_keyword(line)
    } else {
        is_line_with_offset(line, difference)
    };
    if !is_correct {
        let expected = expected_line(difference);
        let message = format!(
            "Incorrect line number for `{}`; use `{expected}` instead of `{}`.",
            node.method_name(),
            line.source()
        );
        cx.add(line, message, |fix| fix.replace(line, expected));
    }
}

fn register<'a>(cx: &Cx<'a>, node: Node<'a>, fix: impl FnOnce(&mut Corrector<'a>)) {
    let message = if node.is_method("eval") {
        MSG_EVAL.to_owned()
    } else {
        format!(
            "Pass `__FILE__` and `__LINE__` to `{}`.",
            node.method_name()
        )
    };
    cx.add(node, message, fix);
}

impl<'a> Cop<'a> for EvalWithLocation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_eval = node.is_method("eval");
        if is_eval
            && node
                .receiver()
                .is_some_and(|r| !r.is_global_const("Kernel"))
        {
            return;
        }
        let arguments = node.arguments();
        let (Some(&code), Some(&last)) = (arguments.first(), arguments.last()) else {
            return;
        };
        if !code.is_any(&[Kind::Str, Kind::Dstr]) {
            return;
        }
        let missing = || expected_line(line_difference(last, code));
        let location = arguments.get(if is_eval { 2.. } else { 1.. });
        match location.unwrap_or_default() {
            [] if is_eval && arguments.len() < 2 => register(cx, node, |_| {}),
            [] => register(cx, node, |fix| {
                fix.insert_after(last.range().end(), format!(", __FILE__, {}", missing()));
            }),
            [file] => {
                check_file(cx, node, *file);
                register(cx, node, |fix| {
                    fix.insert_after(last.range().end(), format!(", {}", missing()));
                });
            }
            [file, ..] => {
                check_file(cx, node, *file);
                check_line(cx, node, last, code);
            }
        }
    }
}
