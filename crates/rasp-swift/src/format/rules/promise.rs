use crate::syntax::{Raw, SyntaxKind, TokenKind, TriviaPiece};

#[derive(Clone, Copy, Debug)]
pub enum Promise {
    SameWords,
    SameWordsBut(&'static [&'static str]),
    SameDigits,
    CopiedWords(&'static [&'static str]),
    DroppedCopies(&'static [&'static str]),
    MovedWords(&'static [&'static str]),
    MovedImports,
}

impl Promise {
    pub fn is_kept(self, before: Raw<'_>, after: Raw<'_>) -> bool {
        holds(before, after, &|before, after| {
            self.is_kept_between(before, after)
        })
    }

    fn is_kept_between(self, before: Raw<'_>, after: Raw<'_>) -> bool {
        match self {
            Self::SameWords => words(before, &[]) == words(after, &[]),
            Self::SameWordsBut(free) => words(before, free) == words(after, free),
            Self::SameDigits => without_separators(before) == without_separators(after),
            Self::CopiedWords(free) => has_only_copies(&words(before, free), &words(after, free)),
            Self::DroppedCopies(free) => has_only_copies(&words(after, free), &words(before, free)),
            Self::MovedWords(free) => sorted(words(before, free)) == sorted(words(after, free)),
            Self::MovedImports => {
                let (before, after) = (Imports::new(before), Imports::new(after));
                before.imports == after.imports && before.others == after.others
            }
        }
    }
}

fn holds(before: Raw<'_>, after: Raw<'_>, check: &impl Fn(Raw<'_>, Raw<'_>) -> bool) -> bool {
    holds_in_parts(before, after, check) || check(before, after)
}

fn holds_in_parts(
    before: Raw<'_>,
    after: Raw<'_>,
    check: &impl Fn(Raw<'_>, Raw<'_>) -> bool,
) -> bool {
    if std::ptr::eq(before, after) {
        return true;
    }
    let parts = || before.children().iter().zip(after.children());
    let has_same_shape = before.kind == after.kind
        && !before.children().is_empty()
        && before.children().len() == after.children().len()
        && parts().all(|(before, after)| before.is_some() == after.is_some());
    if !has_same_shape {
        return check(before, after);
    }
    parts().all(|(before, after)| match (before, after) {
        (Some(before), Some(after)) => holds_in_parts(before, after, check),
        _ => true,
    })
}

pub fn keeps_comments(before: Raw<'_>, after: Raw<'_>) -> bool {
    holds(before, after, &has_all_comments)
}

fn has_all_comments(before: Raw<'_>, after: Raw<'_>) -> bool {
    let mut remaining = sorted(comments(after)).into_iter();
    sorted(comments(before))
        .into_iter()
        .all(|comment| remaining.any(|other| other == comment))
}

pub fn keeps_words_of_comments(before: Raw<'_>, after: Raw<'_>) -> bool {
    holds(before, after, &|before, after| {
        words_of_comments(before) == words_of_comments(after)
    })
}

fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
    items.sort_unstable();
    items
}

fn has_only_copies(before: &[&str], after: &[&str]) -> bool {
    let mut known = before.to_vec();
    known.sort_unstable();
    known.dedup();
    let mut rest = after.iter();
    before.iter().all(|word| rest.any(|other| other == word))
        && after.iter().all(|word| known.binary_search(word).is_ok())
}

fn words<'a>(root: Raw<'a>, free: &[&str]) -> Vec<&'a str> {
    let mut words = Vec::new();
    for_each_token(root, &mut |_, text| {
        if !free.contains(&text) {
            words.push(text);
        }
    });
    words
}

fn without_separators(root: Raw<'_>) -> String {
    let mut text = String::new();
    for_each_token(root, &mut |kind, word| {
        if matches!(kind, TokenKind::IntegerLiteral | TokenKind::FloatLiteral) {
            text.extend(word.chars().filter(|character| *character != '_'));
        } else {
            text.push_str(word);
        }
        text.push('\n');
    });
    text
}

#[derive(Default)]
struct Imports<'a> {
    imports: Vec<Vec<&'a str>>,
    others: Vec<&'a str>,
}

impl<'a> Imports<'a> {
    fn new(root: Raw<'a>) -> Self {
        let mut found = Self::default();
        found.visit(root);
        found.imports.sort_unstable();
        found.imports.dedup();
        found
    }

    fn visit(&mut self, node: Raw<'a>) {
        if node.kind == SyntaxKind::ImportDecl {
            self.imports.push(words(node, &[]));
            return;
        }
        if node.token().is_some() {
            self.others.extend(words(node, &[";"]));
            return;
        }
        for child in node.children().iter().flatten() {
            self.visit(child);
        }
    }
}

fn for_each_token<'a>(node: Raw<'a>, read: &mut impl FnMut(TokenKind, &'a str)) {
    if let Some(token) = node.token() {
        if token.present && !token.text.is_empty() {
            read(token.kind, token.text);
        }
        return;
    }
    for child in node.children().iter().flatten() {
        for_each_token(child, read);
    }
}

fn comments(root: Raw<'_>) -> Vec<&str> {
    let mut comments = Vec::new();
    collect_comments(root, &mut comments);
    comments
}

fn collect_comments<'a>(node: Raw<'a>, comments: &mut Vec<&'a str>) {
    if let Some(token) = node.token() {
        comments.extend(
            token
                .leading
                .iter()
                .chain(token.trailing)
                .filter_map(TriviaPiece::comment_text),
        );
        return;
    }
    for child in node.children().iter().flatten() {
        collect_comments(child, comments);
    }
}

fn words_of_comments(root: Raw<'_>) -> String {
    comments(root)
        .into_iter()
        .flat_map(str::chars)
        .filter(|character| !matches!(character, '/' | '*') && !character.is_whitespace())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Promise, keeps_comments, keeps_words_of_comments};
    use crate::arena::Arena;
    use crate::parser::{LanguageMode, parse_source_file};
    use crate::syntax::Raw;

    fn compare(before: &str, after: &str, check: impl Fn(Raw<'_>, Raw<'_>) -> bool) -> bool {
        let arena = Arena::new();
        let parse = |source| {
            parse_source_file(&arena, arena.str(source), LanguageMode::Swift6)
                .expect("the source parses")
                .raw()
        };
        check(parse(before), parse(after))
    }

    fn is_kept(promise: Promise, before: &str, after: &str) -> bool {
        compare(before, after, |before, after| {
            promise.is_kept(before, after)
        })
    }

    #[test]
    fn a_lost_label_breaks_the_promise() {
        let labelled = "switch a {\ncase let .m(b, c: c): break\n}\n";
        let promise = Promise::CopiedWords(&["let"]);
        assert!(is_kept(
            promise,
            labelled,
            "switch a {\ncase .m(let b, c: let c): break\n}\n"
        ));
        assert!(!is_kept(
            promise,
            labelled,
            "switch a {\ncase .m(let b, let c): break\n}\n"
        ));
    }

    #[test]
    fn only_free_words_may_change() {
        let promise = Promise::SameWordsBut(&["return"]);
        assert!(is_kept(promise, "f { return a }\n", "f { a }\n"));
        assert!(!is_kept(promise, "f { return a }\n", "f { b }\n"));
        assert!(!is_kept(promise, "f { return a }\n", "f { }\n"));
        assert!(!is_kept(
            Promise::SameWords,
            "f { return a }\n",
            "f { a }\n"
        ));
    }

    #[test]
    fn digits_stay() {
        let promise = Promise::SameDigits;
        assert!(is_kept(promise, "a(10000)\n", "a(10_000)\n"));
        assert!(!is_kept(promise, "a(10000)\n", "a(1_000)\n"));
        assert!(!is_kept(promise, "a_b\n", "ab\n"));
    }

    #[test]
    fn copies_repeat_words_of_the_source() {
        let promise = Promise::CopiedWords(&[",", ":"]);
        assert!(is_kept(promise, "var a, b: C\n", "var a: C\nvar b: C\n"));
        assert!(!is_kept(promise, "var a, b: C\n", "var a: C\nvar b: D\n"));
        assert!(!is_kept(promise, "var a, b: C\n", "var a: C\n"));
    }

    #[test]
    fn dropped_copies_leave_one_behind() {
        let promise = Promise::DroppedCopies(&["(", ")", "[", "]"]);
        assert!(is_kept(
            promise,
            "var a: [B] = [B]()\n",
            "var a: [B] = []\n"
        ));
        assert!(!is_kept(
            promise,
            "var a: [B] = [C]()\n",
            "var a: [B] = []\n"
        ));
        assert!(!is_kept(
            promise,
            "var a: [B] = [B]()\n",
            "var a: [C] = []\n"
        ));
    }

    #[test]
    fn moved_words_are_all_there() {
        let promise = Promise::MovedWords(&["if", "guard", "else", "{", "}"]);
        let source = "if a { b() } else { c() }\n";
        assert!(is_kept(promise, source, "guard a else { c() }\nb()\n"));
        assert!(!is_kept(promise, source, "guard a else { c() }\nc()\n"));
    }

    #[test]
    fn imports_may_move_and_lose_their_doubles() {
        let promise = Promise::MovedImports;
        let source = "import B\nimport A\nimport B\na()\nb()\n";
        assert!(is_kept(promise, source, "import A\nimport B\na()\nb()\n"));
        assert!(!is_kept(promise, source, "import A\na()\nb()\n"));
        assert!(!is_kept(promise, source, "import A\nimport B\nb()\na()\n"));
    }

    #[test]
    fn what_moves_between_siblings_is_compared_as_a_whole() {
        let (before, after) = ("a()\nb()\n", "b()\na()\n");
        assert!(is_kept(Promise::MovedWords(&[]), before, after));
        assert!(!is_kept(Promise::SameWords, before, after));
        let (before, after) = ("a() // c\nb()\n", "a()\nb() // c\n");
        assert!(compare(before, after, keeps_comments));
        assert!(compare(before, after, keeps_words_of_comments));
        assert!(!compare(before, "a() // d\nb()\n", keeps_comments));
    }

    #[test]
    fn comments_are_compared() {
        let source = "/** a\n * b */\nlet c = 1 // d\n";
        assert!(!compare(source, "let c = 1 // d\n", keeps_comments));
        assert!(compare(source, source, keeps_comments));
        let slashes = "/// a\n/// b\nlet c = 1 // d\n";
        assert!(compare(source, slashes, keeps_words_of_comments));
        let shorter = "/// a\nlet c = 1 // d\n";
        assert!(!compare(source, shorter, keeps_words_of_comments));
    }
}
