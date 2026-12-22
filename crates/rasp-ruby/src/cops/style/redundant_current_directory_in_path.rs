use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["require_relative"],
    autocorrect: true,
    make: |_| Box::new(RedundantCurrentDirectoryInPath),
    ..CopDef::new("Style/RedundantCurrentDirectoryInPath")
};

struct RedundantCurrentDirectoryInPath;

crate::regexes! {
    CURRENT_DIRECTORY = r"\./+";
}

fn leading_content(path: Node<'_>) -> Option<&str> {
    match path.kind() {
        Kind::Str => path.str_value(),
        Kind::Dstr => path
            .node(0)
            .filter(|first| first.is(Kind::Str))
            .and_then(Node::str_value),
        _ => None,
    }
}

impl<'a> Cop<'a> for RedundantCurrentDirectoryInPath {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(path) = node.first_argument() else {
            return;
        };
        let (Some(found), Some(prefix)) = (
            CURRENT_DIRECTORY.find(path.source()),
            leading_content(path)
                .and_then(|content| CURRENT_DIRECTORY.find(content))
                .filter(|prefix| prefix.start() == 0),
        ) else {
            return;
        };
        let begin = path.begin_pos() + path.source()[..found.start()].char_len();
        let range = cx.range(begin, begin + prefix.end());
        cx.add(
            range,
            "Remove the redundant current directory path.",
            |fix| {
                fix.remove(range);
            },
        );
    }
}
