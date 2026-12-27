use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::description::{
    description_text, is_replaceable_with, keeps_code, without_outer_chars,
};
use crate::cops::rspec::language::{EXAMPLE_GROUPS, EXAMPLES, Language};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |_| Box::new(ExcessiveDocstringSpacing),
    ..CopDef::new("RSpec/ExcessiveDocstringSpacing")
};

struct ExcessiveDocstringSpacing;

crate::regexes! {
    EXCESSIVE = r"\A[[:blank:]]|[[:blank:]]\z|[^[[:space:]]][[:blank:]]{2,}[^[[:blank:]]]";
    BLANKS = r"[[:blank:]]{2,}";
    OUTER_BLANK = r"\A[[:blank:]]|[[:blank:]]\z";
}

fn starts_with_text(description: Node<'_>) -> bool {
    description.is(Kind::Str)
        || (description.is(Kind::Dstr)
            && description.node(0).is_some_and(|first| {
                first.is_any(&[Kind::Str, Kind::Dstr])
                    || first.each_node().any(|inner| inner.is(Kind::Sym))
            }))
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !Language::of(cx).is_rspec_call(node, EXAMPLES.or(EXAMPLE_GROUPS)) {
        return None;
    }
    let description = node
        .first_argument()
        .filter(|text| starts_with_text(*text))?;
    let text = description_text(description);
    if description.is_heredoc() || !EXCESSIVE.is_match(&text) {
        return None;
    }
    let range = without_outer_chars(description);
    cx.add(range, "Excessive whitespace.", |fix| {
        let single = BLANKS.replace_all(&text, |_| " ".to_owned());
        let stripped = OUTER_BLANK.replace_all(&single, |_| String::new());
        if is_replaceable_with(description, &stripped) && keeps_code(description, &stripped) {
            fix.replace(range, stripped);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for ExcessiveDocstringSpacing {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
