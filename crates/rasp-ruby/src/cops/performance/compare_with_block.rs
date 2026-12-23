use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(CompareWithBlock),
    ..CopDef::new("Performance/CompareWithBlock")
};

crate::patterns! {
    COMPARE = r"(block $(send _ {:sort :sort! :min :max :minmax}) (args (arg $_) (arg $_)) (send $(send (lvar $_) _ ...) :<=> $(send (lvar $_) _ ...)))";
}

struct CompareWithBlock;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = COMPARE.captures(node)?;
    let (send, first, second) = (found[0].node()?, found[1].sym(), found[2].sym());
    let (left, right) = (found[3].node()?, found[5].node()?);
    let method = left.method_name();
    if found[4].sym() != first
        || found[6].sym() != second
        || right.method_name() != method
        || left.arguments() != right.arguments()
    {
        return None;
    }
    let arguments = left.arguments();
    let is_same = method == "[]" && matches!(send.method_name(), "min" | "max");
    let (instead, value) = match arguments[..] {
        [key] if method == "[]" && key.is_any(&[Kind::Sym, Kind::Str, Kind::Int]) => {
            let key = key.source();
            (format!(" {{ |a| a[{key}] }}"), format!("[{key}]"))
        }
        [] if method != "[]" => (format!("(&:{method})"), format!(".{method}")),
        _ => return None,
    };
    let current = send.method_name();
    let better = match current {
        "sort" => "sort_by",
        "sort!" => "sort_by!",
        "min" => "min_by",
        "max" => "max_by",
        _ => "minmax_by",
    };
    let range = send.loc_selector()?.join(node.loc_end()?);
    cx.add(
        range,
        format!(
            "Use `{better}{instead}` instead of `{current} {{ |{first}, {second}| {first}{value} <=> {second}{value} }}`."
        ),
        |fix| {
            if is_same || !cx.keeps_code() {
                fix.replace(range, format!("{better}{instead}"));
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for CompareWithBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
