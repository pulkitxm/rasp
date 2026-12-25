use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::split;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["expand_path"],
    autocorrect: true,
    make: |_| Box::new(ExpandPathArguments),
    ..CopDef::new("Style/ExpandPathArguments")
};

struct ExpandPathArguments;

const PATHNAME_MSG: &str = "Use `Pathname(__dir__).expand_path` instead of \
                            `Pathname(__FILE__).parent.expand_path`.";
const PATHNAME_NEW_MSG: &str = "Use `Pathname.new(__dir__).expand_path` instead of \
                                `Pathname.new(__FILE__).parent.expand_path`.";

fn strip_quotes(source: &str) -> &str {
    let mut chars = source.chars();
    chars.next_back();
    chars.next();
    chars.as_str()
}

fn depth(path: &str) -> usize {
    split(path, "/").iter().filter(|part| **part != ".").count()
}

fn parent_path(path: &str) -> String {
    let mut parts = split(path, "/");
    parts.retain(|part| *part != ".");
    if let Some(index) = parts.iter().position(|part| *part == "..") {
        parts.remove(index);
    }
    parts.join("/")
}

fn check_file<'a>(cx: &Cx<'a>, node: Node<'a>, path: Node<'a>, directory: Node<'a>) {
    let Some(selector) = node.loc_selector() else {
        return;
    };
    let current = strip_quotes(path.source());
    let parent = parent_path(current);
    let depth = depth(current);
    let directory_name = if depth == 0 { "__FILE__" } else { "__dir__" };
    let new_path = if parent.is_empty() {
        String::new()
    } else {
        format!("'{parent}', ")
    };
    let message = format!(
        "Use `expand_path({new_path}{directory_name})` instead of \
         `expand_path('{current}', __FILE__)`."
    );
    cx.add(selector, message, |fix| {
        if depth < 2 {
            fix.replace(path.range().join(directory.range()), directory_name);
        } else {
            fix.replace(path, format!("'{parent}'"));
            fix.replace(directory, "__dir__");
        }
    });
}

fn pathname_parent<'a>(node: Node<'a>) -> Option<(Node<'a>, Node<'a>, &'static str)> {
    let parent = node.receiver().filter(|parent| {
        node.child_count() == 2
            && parent.is(Kind::Send)
            && parent.child_count() == 2
            && parent.is_method("parent")
    })?;
    let pathname = parent
        .receiver()
        .filter(|p| p.is(Kind::Send) && p.child_count() == 3)?;
    let message = match (pathname.receiver(), pathname.method_name()) {
        (None, "Pathname") => PATHNAME_MSG,
        (Some(class), "new") if class.is_global_const("Pathname") => PATHNAME_NEW_MSG,
        _ => return None,
    };
    Some((parent, pathname.first_argument()?, message))
}

fn correct_pathname<'a>(fix: &mut Corrector<'a>, parent: Node<'a>, directory: Node<'a>) {
    fix.replace(directory, "__dir__");
    for range in [parent.loc_dot(), parent.loc_selector()]
        .into_iter()
        .flatten()
    {
        fix.remove(range);
    }
}

impl<'a> Cop<'a> for ExpandPathArguments {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_some_and(|r| r.is_global_const("File")) {
            if let [path, directory] = node.arguments()[..]
                && directory.source() == "__FILE__"
                && path.is(Kind::Str)
            {
                check_file(cx, node, path, directory);
            }
        } else if let Some((parent, directory, message)) = pathname_parent(node)
            && directory.source() == "__FILE__"
        {
            cx.add(node, message, |fix| {
                correct_pathname(fix, parent, directory);
            });
        }
    }
}
