use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::ast::{Child, Node};
use crate::dedent;
use crate::kind::Kind;

#[must_use]
pub fn fingerprint(root: Option<Node<'_>>) -> u64 {
    let mut hasher = DefaultHasher::new();
    if let Some(root) = root {
        hash_node(root, &mut hasher);
        dedent::hash(root, &mut hasher);
    }
    hasher.finish()
}

fn text_parts<'a>(node: Node<'a>, out: &mut Vec<Child<'a>>) {
    for child in node.children() {
        let Child::Node(part) = child else {
            out.push(child);
            continue;
        };
        let only = part.child(0).node();
        let is_wrapped = part.is(Kind::Begin)
            && part.child_count() == 1
            && only.is_some_and(|n| n.is_any(&[Kind::Str, Kind::Dstr]));
        if part.is(Kind::Dstr) || is_wrapped {
            text_parts(part, out);
        } else {
            out.push(child);
        }
    }
}

fn hash_text(node: Node<'_>, hasher: &mut DefaultHasher) {
    let mut parts = Vec::new();
    text_parts(node, &mut parts);
    let mut text = Vec::new();
    for part in parts {
        match part {
            Child::Node(inner) if inner.is(Kind::Str) => {
                text.extend_from_slice(inner.child(0).bytes().unwrap_or_default());
            }
            Child::Str(bytes) => text.extend_from_slice(bytes),
            Child::Node(inner) => {
                std::mem::take(&mut text).hash(hasher);
                hash_node(inner, hasher);
            }
            _ => {}
        }
    }
    text.hash(hasher);
}

fn hash_node(node: Node<'_>, hasher: &mut DefaultHasher) {
    if node.is_any(&[Kind::Str, Kind::Dstr]) {
        Kind::Str.hash(hasher);
        hash_text(node, hasher);
        return;
    }
    if node.is(Kind::Int) && node.source() == "__LINE__" {
        "__LINE__".hash(hasher);
        return;
    }
    node.kind().hash(hasher);
    node.child_count().hash(hasher);
    for child in node.children() {
        match child {
            Child::Node(inner) => hash_node(inner, hasher),
            Child::None => 0u8.hash(hasher),
            Child::Sym(name) => name.hash(hasher),
            Child::Str(bytes) => bytes.hash(hasher),
            Child::Int(value) => value.hash(hasher),
            Child::Float(value) => value.hash(hasher),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fingerprint;
    use crate::parse::parse;
    use crate::source::Source;

    fn meaning(text: &str) -> u64 {
        let src = Source::new("a.rb", text.to_owned());
        let parsed = parse(&src, 31);
        assert!(parsed.is_valid());
        fingerprint(parsed.tree.root())
    }

    #[test]
    fn a_moved_line_number_keeps_the_meaning() {
        assert_eq!(meaning("a __LINE__ + 1\n"), meaning("\na __LINE__ + 1\n"));
        assert_ne!(meaning("a __LINE__ + 1\n"), meaning("a __LINE__ + 2\n"));
        assert_ne!(meaning("a 1\n"), meaning("a 2\n"));
    }

    #[test]
    fn a_split_string_keeps_the_meaning_and_a_changed_one_does_not() {
        assert_eq!(meaning("a 'bc'\n"), meaning("a 'b' \\\n  'c'\n"));
        assert_ne!(meaning("a 'bc'\n"), meaning("a 'b c'\n"));
    }

    #[test]
    fn a_heredoc_whose_text_loses_a_tab_changes_the_meaning() {
        let before = "a = <<~EOS\n      b\n\tc\n\tEOS\n";
        let after = "a = <<~EOS\n       b\n  c\n\tEOS\n";
        assert_ne!(meaning(before), meaning(after));
    }

    #[test]
    fn blank_lines_that_ruby_counts_as_indentation_change_the_meaning() {
        for (before, after) in [
            ("p <<~T\n    \n  a\nT\n", "p <<~T\n  #{'  '}\n  a\nT\n"),
            ("p <<~T\n    \nT\n", "p <<~T\n#{'    '}\nT\n"),
            ("p <<~T\n  a\n  \nb\nT\n", "p <<~T\n  a\n#{'  '}\nb\nT\n"),
        ] {
            assert_ne!(meaning(before), meaning(after), "{before}");
        }
        assert_eq!(
            meaning("p <<~T\n  a\n    \n  b\nT\n"),
            meaning("p <<~T\n    a\n    #{'  '}\n    b\nT\n"),
        );
        assert_eq!(
            meaning("p <<-T\na\n  b\n  T\n"),
            meaning("p <<~T\n  a\n    b\nT\n"),
        );
    }
}
