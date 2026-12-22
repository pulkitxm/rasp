use fancy_regex::{Assertion, Expr};
use regex::Regex;

const MAXIMUM_SIZE: usize = 1 << 20;

pub fn loose(pattern: &str) -> Option<Regex> {
    let tree = Expr::parse_tree(pattern).ok()?;
    let mut text = String::new();
    loosened(&tree.expr).to_str(&mut text, 0);
    regex::RegexBuilder::new(&text)
        .size_limit(MAXIMUM_SIZE)
        .build()
        .ok()
}

fn loosened(expression: &Expr) -> Expr {
    let all = |children: &[Expr]| children.iter().map(loosened).collect();
    match expression {
        Expr::Empty
        | Expr::Any { .. }
        | Expr::Literal { .. }
        | Expr::Delegate { .. }
        | Expr::Assertion(Assertion::WordBoundary | Assertion::NotWordBoundary) => {
            expression.clone()
        }
        Expr::Concat(children) => Expr::Concat(all(children)),
        Expr::Alt(children) => Expr::Alt(all(children)),
        Expr::Group(child) => loosened(child),
        Expr::AtomicGroup(child) => loosened(child),
        Expr::Repeat {
            child,
            lo,
            hi,
            greedy,
        } => Expr::Repeat {
            child: Box::new(loosened(child)),
            lo: *lo,
            hi: *hi,
            greedy: *greedy,
        },
        Expr::Assertion(_)
        | Expr::LookAround(..)
        | Expr::KeepOut
        | Expr::ContinueFromPreviousMatchEnd => Expr::Empty,
        _ => anything(),
    }
}

fn anything() -> Expr {
    Expr::Repeat {
        child: Box::new(Expr::Any {
            newline: true,
            crlf: false,
        }),
        lo: 0,
        hi: usize::MAX,
        greedy: true,
    }
}

#[cfg(test)]
mod tests {
    use super::loose;

    #[test]
    fn a_loose_pattern_matches_whatever_the_pattern_matches() {
        for (pattern, text) in [
            (r"(\w+) = \1", "a = a"),
            (r"(?<!x)a(?=b)", "ab"),
            (r"(?>a+)b", "aab"),
            (r"(?ms)^\s*b$", "a\n  b\nc"),
            (r"(?i)HTTP(?!s)", "http:"),
            (r"(a)?(?(1)b|c)", "c"),
        ] {
            let strict = fancy_regex::Regex::new(pattern).unwrap();
            assert!(strict.is_match(text).unwrap(), "{pattern}");
            assert!(loose(pattern).unwrap().is_match(text), "{pattern}");
        }
    }

    #[test]
    fn a_loose_pattern_still_needs_its_words() {
        assert!(
            !loose(r"@State (\w+)[^{]*self\.\1")
                .unwrap()
                .is_match("self.a")
        );
        assert!(!loose(r"(?<!x)abc(?=b)").unwrap().is_match("ab"));
    }
}
