use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str],
    autocorrect: true,
    make: |_| {
        Box::new(FileNull {
            has_dev_null: false,
        })
    },
    ..CopDef::new("Style/FileNull")
};

struct FileNull {
    has_dev_null: bool,
}

impl<'a> Cop<'a> for FileNull {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        self.has_dev_null = cx.root.is_some_and(|root| {
            root.descendants_of(&[Kind::Str]).any(|node| {
                node.str_value()
                    .is_some_and(|value| value.eq_ignore_ascii_case("/dev/null"))
            })
        });
    }

    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(value) = node.str_value() else {
            return;
        };
        let is_null = match value.to_ascii_lowercase().as_str() {
            "/dev/null" | "nul:" => true,
            "nul" => self.has_dev_null,
            _ => false,
        };
        let is_acceptable = node
            .parent()
            .is_some_and(|parent| parent.is_any(&[Kind::Array, Kind::Pair, Kind::Dstr]));
        if is_null && !is_acceptable {
            let message = format!("Use `File::NULL` instead of `{value}`.");
            cx.add(node, message, |fix| fix.replace(node, "File::NULL"));
        }
    }
}
