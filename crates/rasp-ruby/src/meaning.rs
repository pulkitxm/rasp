use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::ast::{Child, Node};
use crate::dedent;
use crate::kind::Kind;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Spaces {
    Count,
    Ignored,
}

#[must_use]
pub fn fingerprint(root: Option<Node<'_>>) -> u64 {
    let mut hasher = DefaultHasher::new();
    hash_root(root, Spaces::Count).hash(&mut hasher);
    if let Some(root) = root {
        dedent::hash(root, &mut hasher);
    }
    hasher.finish()
}

#[must_use]
pub fn fingerprint_without_spaces(root: Option<Node<'_>>) -> u64 {
    hash_root(root, Spaces::Ignored)
}

fn hash_root(root: Option<Node<'_>>, spaces: Spaces) -> u64 {
    let mut hasher = DefaultHasher::new();
    root.map(|node| hash_node(node, spaces, &mut hasher))
        .hash(&mut hasher);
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

fn hash_text(node: Node<'_>, spaces: Spaces, hasher: &mut DefaultHasher) {
    let mut parts = Vec::new();
    text_parts(node, &mut parts);
    let mut text = Vec::new();
    let read = |bytes: &[u8], text: &mut Vec<u8>| {
        let counts = |byte: &u8| spaces == Spaces::Count || !byte.is_ascii_whitespace();
        text.extend(bytes.iter().copied().filter(counts));
    };
    for part in parts {
        match part {
            Child::Node(inner) if inner.is(Kind::Str) => {
                read(inner.child(0).bytes().unwrap_or_default(), &mut text);
            }
            Child::Str(bytes) => read(bytes, &mut text),
            Child::Node(inner) => {
                std::mem::take(&mut text).hash(hasher);
                hash_node(inner, spaces, hasher);
            }
            _ => {}
        }
    }
    text.hash(hasher);
}

fn hash_node(node: Node<'_>, spaces: Spaces, hasher: &mut DefaultHasher) {
    if node.is_any(&[Kind::Str, Kind::Dstr]) {
        Kind::Str.hash(hasher);
        hash_text(node, spaces, hasher);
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
            Child::Node(inner) => hash_node(inner, spaces, hasher),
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
    use super::{fingerprint, fingerprint_without_spaces};
    use crate::ast::Node;
    use crate::parse::parse;
    use crate::source::Source;

    fn read(text: &str, fingerprint: impl Fn(Option<Node<'_>>) -> u64) -> u64 {
        let src = Source::new("a.rb", text.to_owned());
        let parsed = parse(&src, 31);
        assert!(parsed.is_valid());
        fingerprint(parsed.tree.root())
    }

    fn meaning(text: &str) -> u64 {
        read(text, fingerprint)
    }

    #[test]
    fn only_spaces_in_a_text_may_differ_without_spaces() {
        let loose = |text: &str| read(text, fingerprint_without_spaces);
        let before = "a(/b\n   c/x, <<~T)\n    d  e\n  T\n";
        let after = "a(/b\n c/x, <<~T)\n  d e\nT\n";
        assert_ne!(meaning(before), meaning(after));
        assert_eq!(loose(before), loose(after));
        assert_ne!(loose(before), loose(&after.replace("d e", "d f")));
        assert_ne!(loose(before), loose(&after.replace("a(", "b(")));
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
    fn an_escaped_tab_that_ruby_takes_for_indentation_changes_the_meaning() {
        let tab = |margin: &str, less: &str| {
            meaning(&format!("p <<~T\n{margin}b\n{margin} \n{less}\\ty\nT\n"))
        };
        assert_ne!(tab(" ", ""), tab("        ", "       "));
    }

    #[test]
    fn blank_lines_that_ruby_counts_as_indentation_change_the_meaning() {
        for (before, after) in [
            ("p <<~T\n    \n  a\nT\n", "p <<~T\n  #{'  '}\n  a\nT\n"),
            ("p <<~T\n    \nT\n", "p <<~T\n#{'    '}\nT\n"),
            ("p <<~T\n  a\n  \nb\nT\n", "p <<~T\n  a\n#{'  '}\nb\nT\n"),
            (
                "p <<~T\n    \n  \\s \nT\n",
                "p <<~T\n    \n  \\s#{' '}\nT\n",
            ),
            (
                "p(<<~T \"x\")\n  #{a} \nT\n",
                "p(<<~T \"x\")\n  #{a}#{' '}\nT\n",
            ),
        ] {
            assert_ne!(meaning(before), meaning(after), "{before}");
        }
        assert_eq!(
            meaning("p <<~T\n  a\n    \n  b\nT\n"),
            meaning("p <<~T\n    a\n    #{'  '}\n    b\nT\n"),
        );
        assert_eq!(
            meaning("p <<~T\n a\n  \u{3000}\nT\n"),
            meaning("p <<~T\n a\n #{' \u{3000}'}\nT\n"),
        );
        assert_eq!(meaning("p <<~T\n  \\#\nT\n"), meaning("p <<~T\n  #\nT\n"),);
        assert_eq!(
            meaning("p <<-T\na\n  b\n  T\n"),
            meaning("p <<~T\n  a\n    b\nT\n"),
        );
    }
}
