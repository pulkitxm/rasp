use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role};
use crate::words;

pub(super) const INDENTED_END: &str =
    "the end of this text must stand at the start of its line";

pub(super) fn indented_ends(script: &Script<'_>, found: &mut Found) {
    let tree = &script.tree;
    for id in tree.ids().filter(|id| tree.role(*id) == Role::Heredoc) {
        let Some(Node::Redirect(redirect)) = tree.parent(id).and_then(|id| tree.node(id)) else {
            continue;
        };
        let Some(end) = words::literal(&redirect.word).filter(|_| redirect.op.text() == "<<")
        else {
            continue;
        };
        let mut start = script.span(id).0;
        for line in script.source(id).split_inclusive('\n') {
            let text = line.trim_end_matches('\n');
            if text.trim_start_matches([' ', '\t']) == end && text != end {
                found.add(1039, (start, start), INDENTED_END);
            }
            start += line.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn an_indented_end_is_reported() {
        assert_eq!(places(1039, "bash", "a <<X\nb\n  X\nX"), ["3:1-3:1"]);
        assert_eq!(places(1039, "bash", "a <<X\nb\n  X"), ["3:1-3:1"]);
        assert_eq!(places(1072, "bash", "a <<X\nb\n  X"), ["3:4-3:4"]);
        assert_eq!(places(1039, "bash", "a <<-X\nb\n\tX\nb X"), [""; 0]);
        assert_eq!(places(1039, "bash", "a <<X\nb X\nX"), [""; 0]);
    }
}
