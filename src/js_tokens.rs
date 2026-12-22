use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_parser::config::TokensParserConfig;
use oxc_span::{SourceType, Span};

use crate::comments::{Comment, Lexed};
use crate::fmt::depth::{Syntax, nesting};

const DEEPEST: usize = 100;

#[derive(Debug)]
pub(crate) struct Script {
    pub(crate) lexed: Lexed,
    pub(crate) markup_text: Vec<(usize, usize)>,
}

const fn bounds(span: Span) -> (usize, usize) {
    (span.start as usize, span.end as usize)
}

pub(crate) fn lex(text: &str, path: &str) -> Option<Script> {
    let source_type = SourceType::from_path(path).ok()?;
    let jsx = source_type.is_javascript() || source_type.is_jsx();
    if nesting(text, Syntax::Script { jsx }) > DEEPEST {
        return None;
    }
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
                .map(|&(start, end)| text[start..end].to_owned())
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
        let long = format!("a = 1{};\n", " + 1".repeat(100_000));
        assert!(lex(&long, "a.js").is_some());
    }
}
