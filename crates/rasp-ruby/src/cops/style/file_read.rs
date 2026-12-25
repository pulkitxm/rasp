use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["open"],
    autocorrect: true,
    make: |_| Box::new(FileRead),
    ..CopDef::new("Style/FileRead")
};

struct FileRead;

const READ_MODES: &[&str] = &["r", "rt", "rb", "r+", "r+t", "r+b"];

crate::patterns! {
    READ = r"{
        (send _ :read)
        (block _ (args (arg _name)) (send (lvar _name) :read))
        (numblock _ 1 (send (lvar :_1) :read))
        (itblock _ :it (send (lvar :it) :read))
    }";
    BLOCK_PASS_READ = "(block-pass (sym :read))";
}

struct Reading<'a> {
    filename: Node<'a>,
    mode: &'a str,
    node: Node<'a>,
}

fn reading<'a>(node: Node<'a>) -> Option<Reading<'a>> {
    node.receiver()
        .filter(|receiver| receiver.is_global_const("File"))?;
    let arguments = node.arguments();
    let (filename, mut rest) = arguments.split_first()?;
    let mut mode = "r";
    if let [argument, others @ ..] = rest
        && argument.is(Kind::Str)
    {
        mode = argument
            .str_value()
            .filter(|mode| READ_MODES.contains(mode))?;
        rest = others;
    }
    let node = match rest {
        [] => node.parent().filter(|parent| READ.matches(*parent))?,
        [block_pass] if BLOCK_PASS_READ.matches(*block_pass) => node,
        _ => return None,
    };
    Some(Reading {
        filename: *filename,
        mode,
        node,
    })
}

impl<'a> Cop<'a> for FileRead {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((reading, selector)) = reading(node).zip(node.loc_selector()) else {
            return;
        };
        let method = if reading.mode.ends_with('b') {
            "binread"
        } else {
            "read"
        };
        cx.add(reading.node, format!("Use `File.{method}`."), |fix| {
            let replacement = format!("{method}({})", reading.filename.source());
            fix.replace(selector.with_end(reading.node.end_pos()), replacement);
        });
    }
}
