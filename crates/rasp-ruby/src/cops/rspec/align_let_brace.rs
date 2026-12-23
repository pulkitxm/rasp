use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::rspec::language::Language;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::spaces;

fn adjacent_groups(lets: Vec<Node<'_>>) -> Vec<Vec<Node<'_>>> {
    let mut groups: Vec<Vec<Node<'_>>> = Vec::new();
    let mut previous: Option<usize> = None;
    let mut was_apart = None;
    for declaration in lets {
        let line = declaration.first_line();
        let is_apart = previous.is_some_and(|previous| previous + 1 != line);
        previous = (!is_apart).then_some(line);
        match groups.last_mut().filter(|_| was_apart == Some(is_apart)) {
            Some(group) => group.push(declaration),
            None => groups.push(vec![declaration]),
        }
        was_apart = Some(is_apart);
    }
    groups
}

pub fn check_let_braces<'a>(
    cx: &Cx<'a>,
    message: &str,
    brace_of: impl Fn(Node<'a>) -> Option<Range<'a>>,
) -> Option<()> {
    let language = Language::of(cx);
    let lets = cx
        .root?
        .each_node()
        .filter(|node| node.is(Kind::Block) && language.is_let(*node) && node.is_single_line())
        .collect();
    for group in adjacent_groups(lets) {
        let braces: Vec<_> = group.into_iter().filter_map(&brace_of).collect();
        let target = braces.iter().map(|brace| brace.column()).max()?;
        for brace in braces.into_iter().filter(|brace| brace.column() != target) {
            cx.add(brace, message, |fix| {
                fix.insert_before(brace, spaces(target - brace.column()));
            });
        }
    }
    Some(())
}
