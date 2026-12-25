use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["open"],
    autocorrect: true,
    make: |_| Box::new(FileTouch),
    ..CopDef::new("Style/FileTouch")
};

struct FileTouch;

const APPEND_MODES: &[&str] = &["a", "a+", "ab", "a+b", "at", "a+t"];

fn appended_file<'a>(node: Node<'a>) -> Option<Node<'a>> {
    let mode = node.node(3).filter(|_| node.child_count() == 4)?;
    let is_append = node.receiver()?.is_global_const("File")
        && mode.is(Kind::Str)
        && APPEND_MODES.contains(&mode.str_value()?);
    is_append.then(|| node.first_argument()).flatten()
}

impl<'a> Cop<'a> for FileTouch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(filename), Some(block)) = (appended_file(node), node.parent()) else {
            return;
        };
        if !block.is(Kind::Block) || block.body().is_some() {
            return;
        }
        let replacement = format!("FileUtils.touch({})", filename.source());
        let message =
            format!("Use `{replacement}` instead of `File.open` in append mode with empty block.");
        cx.add(block, message, |fix| fix.replace(block, &replacement));
    }
}
