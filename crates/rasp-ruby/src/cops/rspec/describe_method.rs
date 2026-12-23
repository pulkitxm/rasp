use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::literal::is_method_description;
use crate::cops::rspec::scope::top_level_groups;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(DescribeMethod),
    ..CopDef::new("RSpec/DescribeMethod")
};

struct DescribeMethod;

fn check(cx: &Cx<'_>) {
    for group in top_level_groups(cx) {
        let call = group
            .send_node()
            .filter(|call| group.is(Kind::Block) && call.is_method("describe"));
        let method = call
            .and_then(|call| call.arguments().get(1).copied())
            .filter(|method| method.is_any(&[Kind::Str, Kind::Dstr]));
        if let Some(method) = method.filter(|method| !is_method_description(*method)) {
            let message = "The second argument to describe should be the method being tested. \
                           '#instance' or '.class'.";
            cx.offense(method, message);
        }
    }
}

impl<'a> Cop<'a> for DescribeMethod {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
