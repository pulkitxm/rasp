use super::exploration::is_test_class;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(TestFileName),
    ..CopDef::new("Minitest/TestFileName")
};

struct TestFileName;

impl<'a> Cop<'a> for TestFileName {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let name = cx.path().rsplit('/').next().unwrap_or_default();
        if name.starts_with("test_") || name.ends_with("_test.rb") {
            return;
        }
        let mut nodes = cx.root.into_iter().flat_map(|root| root.each_node());
        if nodes.any(|node| node.is(Kind::Class) && is_test_class(node)) {
            let message = "Test file path should start with `test_` or end with `_test.rb`.";
            cx.offense(cx.range(0, 0), message);
        }
    }
}
