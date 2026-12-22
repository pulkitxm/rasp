use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) fn string_literal_equality(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.tree.walk() {
            if matches!(source.kind(at), Kind::Equal | Kind::NotEqual) && joins_text(source, at) {
                found.node(source, at, "Compare strings with `equals`");
            }
        }
    })
}

fn joins_text(source: &Source<'_, '_>, at: Ref) -> bool {
    let mut open = vec![at];
    while let Some(at) = open.pop() {
        for child in source.children(at) {
            match source.kind(child) {
                Kind::StringLiteral | Kind::TextBlockLiteralBegin => return true,
                Kind::Plus => open.push(child),
                _ => {}
            }
        }
    }
    false
}
