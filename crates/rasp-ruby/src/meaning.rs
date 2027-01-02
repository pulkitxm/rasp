use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::ast::{Child, LocKey, Node};
use crate::cops::shared::heredoc::{joins_a_literal, other_readings};
use crate::file::Comment;
use crate::kind::Kind;

#[must_use]
pub fn fingerprint(root: Option<Node<'_>>) -> u64 {
    hash(root, false)
}

#[must_use]
pub fn fingerprint_without_layout_of_texts(root: Option<Node<'_>>) -> u64 {
    hash(root, true)
}

#[must_use]
pub fn fingerprint_of_comments(comments: &[Comment<'_>]) -> u64 {
    let texts = comments.iter().filter_map(|comment| {
        let is_before_the_text = |letter: char| letter == '#' || letter.is_whitespace();
        let text = comment.text().trim_start_matches(is_before_the_text);
        let mut words = text.split_whitespace().peekable();
        let _ = words.peek()?;
        let mut hasher = DefaultHasher::new();
        for letter in words.flat_map(str::bytes) {
            hasher.write_u8(letter);
        }
        Some(hasher.finish())
    });
    texts.fold(0, u64::wrapping_add)
}

fn hash(root: Option<Node<'_>>, folds: bool) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut meaning = Meaning {
        hasher: &mut hasher,
        folds,
    };
    root.map(|node| meaning.add(node)).hash(meaning.hasher);
    if let Some(root) = root {
        add_heredocs_with_two_readings(root, folds, &mut hasher);
    }
    hasher.finish()
}

fn may_hold_heredocs(text: &str) -> bool {
    text.match_indices("<<").any(|(at, _)| {
        let next = text.as_bytes().get(at + 2);
        next.is_some_and(|next| !matches!(next, b' ' | b'\n' | b'='))
    })
}

fn add_heredocs_with_two_readings(root: Node<'_>, folds: bool, hasher: &mut DefaultHasher) {
    if !root.src().heredocs_like_ruby || !may_hold_heredocs(root.source()) {
        return;
    }
    for node in root.each_node().filter(|node| node.is_heredoc()) {
        if joins_a_literal(node) {
            node.source().hash(hasher);
            node.loc(LocKey::HeredocBody)
                .map(|body| body.source())
                .hash(hasher);
        }
        let is_folded = folds && node.parent().is_some_and(is_squished);
        if node.source().starts_with("<<~") && !is_folded {
            let readings = other_readings(node);
            if !readings.is_empty() {
                readings.hash(hasher);
            }
        }
    }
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

fn is_free_space(node: Node<'_>) -> bool {
    node.is(Kind::Regexp)
        && node
            .children()
            .filter_map(Child::node)
            .filter(|part| part.is(Kind::Regopt))
            .any(|options| options.children().any(|option| option.sym() == Some("x")))
}

fn is_squished(node: Node<'_>) -> bool {
    node.is(Kind::Send) && matches!(node.sym(1), Some("squish" | "squish!"))
}

fn as_written(text: &[u8], _: bool, _: bool) -> Vec<u8> {
    text.to_vec()
}

fn without_indents(text: &[u8], _: bool, _: bool) -> Vec<u8> {
    let mut starts_a_line = false;
    let keeps = |byte: &u8| {
        let is_indent = starts_a_line && matches!(byte, b' ' | b'\t');
        starts_a_line = is_indent || *byte == b'\n';
        !is_indent
    };
    text.iter().copied().filter(keeps).collect()
}

fn squished(text: &[u8], is_first: bool, is_last: bool) -> Vec<u8> {
    let text = if is_first {
        text.trim_ascii_start()
    } else {
        text
    };
    let text = if is_last { text.trim_ascii_end() } else { text };
    let mut squished = text.to_vec();
    for byte in &mut squished {
        if byte.is_ascii_whitespace() {
            *byte = b' ';
        }
    }
    squished.dedup_by(|next, byte| *next == b' ' && *byte == b' ');
    squished
}

struct Meaning<'h> {
    hasher: &'h mut DefaultHasher,
    folds: bool,
}

impl Meaning<'_> {
    fn add_text(&mut self, node: Node<'_>, fold: fn(&[u8], bool, bool) -> Vec<u8>) {
        let mut parts = Vec::new();
        text_parts(node, &mut parts);
        let mut text = Vec::new();
        let mut is_first = true;
        for part in parts {
            match part {
                Child::Node(inner) if inner.is(Kind::Str) => {
                    text.extend_from_slice(inner.child(0).bytes().unwrap_or_default());
                }
                Child::Str(bytes) => text.extend_from_slice(bytes),
                Child::Node(inner) => {
                    fold(&std::mem::take(&mut text), is_first, false).hash(self.hasher);
                    is_first = false;
                    self.add(inner);
                }
                _ => {}
            }
        }
        fold(&text, is_first, true).hash(self.hasher);
    }

    fn add(&mut self, node: Node<'_>) {
        if node.is_any(&[Kind::Str, Kind::Dstr]) {
            Kind::Str.hash(self.hasher);
            self.add_text(node, as_written);
            return;
        }
        if node.is(Kind::Int) && node.source() == "__LINE__" {
            "__LINE__".hash(self.hasher);
            return;
        }
        node.kind().hash(self.hasher);
        if self.folds && is_free_space(node) {
            self.add_text(node, without_indents);
            return;
        }
        node.child_count().hash(self.hasher);
        let folds_receiver = self.folds && is_squished(node);
        for (index, child) in node.children().enumerate() {
            match child {
                Child::Node(inner)
                    if index == 0 && folds_receiver && inner.is_any(&[Kind::Str, Kind::Dstr]) =>
                {
                    self.add_text(inner, squished);
                }
                Child::Node(inner) => self.add(inner),
                Child::None => 0u8.hash(self.hasher),
                Child::Sym(name) => name.hash(self.hasher),
                Child::Str(bytes) => bytes.hash(self.hasher),
                Child::Int(value) => value.hash(self.hasher),
                Child::Float(value) => value.hash(self.hasher),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fingerprint, fingerprint_of_comments, fingerprint_without_layout_of_texts};
    use crate::file::SourceFile;
    use crate::parse::parse;
    use crate::source::Source;

    fn meaning(text: &str) -> u64 {
        let src = Source::new("a.rb", text.to_owned()).with_heredocs_like_ruby();
        let parsed = parse(&src, 31);
        assert!(parsed.is_valid());
        fingerprint(parsed.tree.root())
    }

    fn comments(text: &str) -> u64 {
        let src = Source::new("a.rb", text.to_owned());
        let parsed = parse(&src, 31);
        let file = SourceFile::new(&src, Some(&parsed.tree), &parsed.tokens, &parsed.comments);
        fingerprint_of_comments(&file.comments)
    }

    #[test]
    fn a_comment_may_move_but_not_change_or_go() {
        let before = comments("#a b\n#\nc # d\n");
        assert_eq!(before, comments("# a b\n# d\nc\n"));
        assert_ne!(before, comments("# a b\nc\n"));
        assert_ne!(before, comments("# a b\nc # e\n"));
        assert_ne!(before, comments("# a b\nc # d\n# d\n"));
        assert_eq!(comments("##a\n"), comments("# #a\n"));
        assert_eq!(comments("### #a\n###\n"), comments("# # a\n"));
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
    fn the_indentation_that_ruby_does_not_read_can_be_left_out() {
        let loose = |text: &str| {
            let src = Source::new("a.rb", text.to_owned());
            let parsed = parse(&src, 31);
            assert!(parsed.is_valid());
            fingerprint_without_layout_of_texts(parsed.tree.root())
        };
        for (before, after, is_same) in [
            ("a = /b\n    c/x\n", "a = /b\n  c/x\n", true),
            ("a = /b\n    c/\n", "a = /b\n  c/\n", false),
            ("a = /b\n    c/x\n", "a = /b\n  d/x\n", false),
            (
                "a = <<-A.squish\n   b\n     c\nA\n",
                "a = <<~A.squish\n  b\n    c\nA\n",
                true,
            ),
            (
                "a = <<-A.squish\n   b\n     c\nA\n",
                "a = <<~A.squish\n  bc\nA\n",
                false,
            ),
            (
                "a = <<-A.strip\n   b\n     c\nA\n",
                "a = <<~A.strip\n  b\n    c\nA\n",
                false,
            ),
        ] {
            assert_eq!(loose(before) == loose(after), is_same, "{before}");
            assert_ne!(meaning(before), meaning(after), "{before}");
        }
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
