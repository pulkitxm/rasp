use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::top_level_groups;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(SpecFilePathSuffix),
    ..CopDef::new("RSpec/SpecFilePathSuffix")
};

struct SpecFilePathSuffix;

fn check(cx: &Cx<'_>) {
    let language = Language::of(cx);
    let has_group = top_level_groups(cx)
        .into_iter()
        .any(|group| language.is_example_group(group));
    if has_group && !cx.path().ends_with("_spec.rb") {
        cx.offense(cx.range(0, 0), "Spec path should end with `_spec.rb`.");
    }
}

impl<'a> Cop<'a> for SpecFilePathSuffix {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
