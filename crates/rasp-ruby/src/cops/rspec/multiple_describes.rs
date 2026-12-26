use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::top_level_groups;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(MultipleDescribes),
    ..CopDef::new("RSpec/MultipleDescribes")
};

struct MultipleDescribes;

fn check(cx: &Cx<'_>) {
    let language = Language::of(cx);
    let mut groups = top_level_groups(cx);
    groups.retain(|group| language.is_example_group(*group));
    if let [first, _, ..] = groups[..]
        && let Some(call) = first.send_node()
    {
        let message = "Do not use multiple top-level example groups - try to nest them.";
        cx.offense(call, message);
    }
}

impl<'a> Cop<'a> for MultipleDescribes {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
