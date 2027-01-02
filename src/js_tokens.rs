use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_parser::config::TokensParserConfig;
use oxc_span::{SourceType, Span};

use crate::comments::{Comment, Lexed};
use crate::fmt::on_large_stack;

const DEEPEST: usize = 100;
const LONGEST_CHAIN: usize = 20_000;

#[derive(Debug)]
pub(crate) struct Script {
    pub(crate) lexed: Lexed,
    pub(crate) markup_text: Vec<(usize, usize)>,
}

const fn bounds(span: Span) -> (usize, usize) {
    (span.start as usize, span.end as usize)
}

const fn is_in_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn may_recurse_deeply(text: &str) -> bool {
    let mut around = Vec::with_capacity(DEEPEST);
    let (mut level, mut tokens, mut branches) = (0_usize, 0_usize, 0_usize);
    let mut ends_a_branch = false;
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' => continue,
            b'(' | b'[' | b'{' => {
                around.push(std::mem::take(&mut level));
                if around.len() >= DEEPEST {
                    return true;
                }
            }
            b',' | b';' => tokens -= std::mem::take(&mut level),
            b')' | b']' | b'}' if !around.is_empty() => {
                tokens -= level;
                level = around.pop().unwrap_or(0);
            }
            _ => {
                if is_in_word(byte) {
                    branches += usize::from(byte == b'e' && ends_a_branch);
                    while let Some((&next, after)) = rest.split_first()
                        && is_in_word(next)
                    {
                        rest = after;
                    }
                }
                tokens += 1;
                level += 1;
                if tokens > LONGEST_CHAIN || branches > LONGEST_CHAIN {
                    return true;
                }
            }
        }
        ends_a_branch = matches!(byte, b';' | b'}');
    }
    false
}

pub(crate) fn lex(text: &str, path: &str) -> Option<Script> {
    if may_recurse_deeply(text) {
        return None;
    }
    on_large_stack(|| parse(text, path)).ok().flatten()
}

fn parse(text: &str, path: &str) -> Option<Script> {
    let source_type = SourceType::from_path(path).ok()?;
    let jsx = source_type.is_javascript() || source_type.is_jsx();
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, source_type.with_jsx(jsx))
        .with_config(TokensParserConfig)
        .parse();
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let mut script = Script {
        lexed: Lexed::default(),
        markup_text: Vec::new(),
    };
    for token in &parsed.tokens {
        let (start, end) = bounds(token.span());
        match token.kind().to_str() {
            "jsx" => script.markup_text.push((start, end)),
            "string" if matches!(text.as_bytes().get(start), Some(b'"' | b'\'')) => {
                script.lexed.strings.push((start, end));
            }
            "/regexp/" | "${}" | "${" | "${expr}" => {
                script.lexed.strings.push((start, end));
            }
            "}" if end - start > 1 => script.lexed.strings.push((start, end)),
            _ => {}
        }
    }
    script
        .lexed
        .comments
        .extend(parsed.program.comments.iter().map(|comment| {
            let (start, end) = bounds(comment.span);
            Comment {
                start,
                end,
                body: text.get(start..end).unwrap_or("").to_owned(),
            }
        }));
    Some(script)
}

#[cfg(test)]
mod tests {
    use super::lex;

    #[test]
    fn strings_templates_patterns_and_markup_text_are_told_apart() {
        let text = "const a: string = 'b'; // c\n\
            const d = <p e=\"f\ng\">h // i {`j ${k + `l`} m`} {/n'/.test(o)}</p>;\n";
        let script = lex(text, "a.tsx").unwrap();
        let parts = |spans: &[(usize, usize)]| -> Vec<String> {
            spans
                .iter()
                .map(|&(start, end)| text.get(start..end).unwrap().to_owned())
                .collect()
        };
        assert_eq!(
            parts(&script.lexed.strings),
            ["'b'", "\"f\ng\"", "`j ${", "`l`", "} m`", "/n'/"]
        );
        assert_eq!(parts(&script.markup_text), ["h // i ", " "]);
        assert_eq!(script.lexed.comments.len(), 1);
    }

    #[test]
    fn broken_and_very_deep_scripts_are_left_to_the_lexer() {
        assert!(lex("const a = ;\n", "a.js").is_none());
        let deep = format!("a = {}{};\n", "(".repeat(100_000), ")".repeat(100_000));
        assert!(lex(&deep, "a.js").is_none());
        for (start, chain, end) in [
            ("a = ", "class extends ", "b {};"),
            ("a = ", "b ** ", "b;"),
            ("let a: ", "keyof ", "b;"),
            ("a = ", "b = ", "b;"),
            ("a = ", "!", "b;"),
            ("a = ", "b ? (c, d) : ", "b;"),
            ("", "if (a) b; else ", "c;"),
            ("", "if (a) { b } else ", "c;"),
            ("", "for (;;) ", "c;"),
            ("a = ", "() => ", "b;"),
            ("a = ", "b + ", "b;"),
        ] {
            for times in [100, 4_000, 9_000, 100_000] {
                drop(lex(
                    &format!("{start}{}{end}\n", chain.repeat(times)),
                    "a.ts",
                ));
            }
        }
        let list = format!("a = [{}];\n", "{ b: 'c' },\n".repeat(50_000));
        assert!(lex(&list, "a.js").is_some());
    }
}
