use std::ops::Range;

use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use oxc_parser::Parser;
use oxc_parser::config::TokensParserConfig;
use oxc_span::{GetSpan, SourceType, Span};

const FENCE: &str = "---";

struct Export<'t> {
    text: &'t str,
    place: Range<usize>,
    is_cut: bool,
}

pub(super) fn keep_whole(source: &str, formatted: String) -> String {
    if !source.contains("export") || source == formatted {
        return formatted;
    }
    let Some(after) = exports(&formatted).filter(|after| after.iter().any(|export| export.is_cut))
    else {
        return formatted;
    };
    let Some(before) = exports(source).filter(|before| before.len() == after.len()) else {
        return formatted;
    };
    let mut kept = String::with_capacity(formatted.len());
    let mut end = 0;
    for (before, after) in before.iter().zip(&after) {
        if before.is_cut || !after.is_cut {
            continue;
        }
        kept.push_str(formatted.get(end..after.place.start).unwrap_or_default());
        let text = before.text.replace("\r\n", "\n");
        if formatted.contains("\r\n") {
            kept.push_str(&text.replace('\n', "\r\n"));
        } else {
            kept.push_str(&text);
        }
        end = after.place.end;
    }
    kept.push_str(formatted.get(end..).unwrap_or_default());
    kept
}

fn code(page: &str) -> Option<Range<usize>> {
    let start = page.find(FENCE)? + FENCE.len();
    let end = start + page.get(start..)?.find(&format!("\n{FENCE}"))? + 1;
    Some(start..end)
}

fn exports(page: &str) -> Option<Vec<Export<'_>>> {
    let place = code(page)?;
    let offset = place.start;
    let code = page.get(place)?;
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, code, SourceType::tsx())
        .with_config(TokensParserConfig)
        .parse();
    if parsed.fatal_error {
        return None;
    }
    let tokens: Vec<(Span, &str)> = parsed
        .tokens
        .iter()
        .map(|token| (token.span(), token.kind().to_str()))
        .collect();
    parsed
        .program
        .body
        .iter()
        .filter(|statement| {
            matches!(
                statement,
                Statement::ExportDeclaration(_)
                    | Statement::ExportNamedDeclaration(_)
                    | Statement::ExportFromDeclaration(_)
                    | Statement::ExportDefaultDeclaration(_)
                    | Statement::ExportAllDeclaration(_)
            )
        })
        .map(|statement| {
            let span = statement.span();
            let start = tokens.partition_point(|(token, _)| token.start < span.start);
            let end = tokens.partition_point(|(token, _)| token.start < span.end);
            let place = span.start as usize..span.end as usize;
            Some(Export {
                text: code.get(place.clone())?,
                place: offset + place.start..offset + place.end,
                is_cut: is_cut(code, tokens.get(start..end)?),
            })
        })
        .collect()
}

fn is_cut(code: &str, tokens: &[(Span, &str)]) -> bool {
    let between = |start: u32, end: u32| code.get(start as usize..end as usize).unwrap_or("");
    let mut open = Vec::new();
    let mut previous: Option<(Span, &str)> = None;
    let mut may_wrap = false;
    for (index, &(span, kind)) in tokens.iter().enumerate() {
        if let Some((last, before)) = previous
            && open.is_empty()
            && !may_wrap
        {
            let gap = between(last.end, span.start);
            let line = gap.split('\n').next().unwrap_or("").trim();
            if gap.contains('\n') && !(matches!(before, "=" | "&") && line.is_empty()) {
                return true;
            }
        }
        match kind {
            "(" | "[" | "{" | "${" => open.push(span.start),
            ")" | "]" | "}" => {
                let start = open.pop().unwrap_or(span.start);
                let ends = tokens.get(index + 1).is_none_or(|(_, next)| *next == ";");
                if open.is_empty()
                    && kind != ")"
                    && between(span.start, span.end).len() == 1
                    && !ends
                    && between(start, span.end).contains('\n')
                {
                    return true;
                }
            }
            "function" | "interface" | "=>" if open.is_empty() => may_wrap = true,
            _ => {}
        }
        previous = Some((span, kind));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{exports, keep_whole};

    fn cut(code: &str) -> bool {
        exports(&format!("---\n{code}\n---\n<p />\n"))
            .unwrap()
            .iter()
            .any(|export| export.is_cut)
    }

    #[test]
    fn statements_that_the_compiler_cuts_short() {
        for code in [
            "export type {\n  A,\n} from \"./a\";",
            "export {\n  a,\n} from \"./a\";",
            "export * from\n  \"./a\";",
            "export type A =\n  | 1\n  | 2;",
            "export type A = B<\n  C\n>;",
            "export type A = B<1> |\n  C;",
            "export type A = B<\n  C\n> &\n  D;",
            "export type A = {\n  a: 1;\n}[];",
            "export type A = (a: 1) => {\n  a: 1;\n}[];",
            "export const a =\n  1 +\n  2;",
            "export const a = // b\n  1;",
            "export const a = b\n  ? 1\n  : 2;",
            "export const a = b\n  .c();",
            "export const a = [\n  1,\n].map(b);",
            "export const a = {\n  b: 1,\n} as const;",
            "export const {\n  a,\n} = b;",
            "export const a: B<\n  C\n> = 1;",
            "export const a = <\n  T,\n>(b: T) => b;",
            "export class A\n  extends B {}",
        ] {
            assert!(cut(code), "{code}");
        }
    }

    #[test]
    fn statements_that_the_compiler_reads_to_their_end() {
        for code in [
            "export type { A } from \"./a\";",
            "export {\n  a,\n};",
            "export type A =\n  B;",
            "export type A = {\n  a: 1;\n};",
            "export type A = B<1> &\n  C & {\n    a: 1;\n  };",
            "export type A = (\n  | 1\n  | 2\n)[];",
            "export type A = (a: 1) =>\n  | 1\n  | 2;",
            "export const a = f(\n  1,\n) as B;",
            "export const a = (b) =>\n  b\n    ? 1\n    : 2;",
            "export const a = `\n${b}\n`.trim();",
            "export const a = `${{\n  b: 1,\n}}`.trim();",
            "export const a = b && {\n  c: 1,\n}",
            "export interface A\n  extends B,\n    C {\n  a: 1;\n}",
            "export async function f(\n  a: 1,\n): Promise<\n  B\n> {\n  return a;\n}",
        ] {
            assert!(!cut(code), "{code}");
        }
    }

    #[test]
    fn only_a_statement_that_became_cut_is_put_back() {
        let source = "---\r\nexport type A = 1|2;\r\nexport const a={ b:1 };\r\n---\r\n";
        let formatted = "---\nexport type A =\n  | 1\n  | 2;\nexport const a = { b: 1 };\n---\n";
        let kept = "---\nexport type A = 1|2;\nexport const a = { b: 1 };\n---\n";
        assert_eq!(keep_whole(source, formatted.to_owned()), kept);
        assert_eq!(keep_whole(formatted, formatted.to_owned()), formatted);
        assert_eq!(
            keep_whole(source, formatted.replace('\n', "\r\n")),
            kept.replace('\n', "\r\n")
        );
    }
}
