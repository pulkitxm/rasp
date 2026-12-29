//! `export` statements of an Astro page's frontmatter, for the compiler of Astro 6 and older ([`crate::JsEmbeddedIn::cuts_exports`]).
//!
//! It moves each one out of the page's function, and looks for its end with a tokenizer, not a parser.
//! After a line break or a `;` outside `()` it takes the statement to end where no bracket is open,
//! so `export type Props = Omit<A, "b">` works on one line and is cut in two where `Omit<` ends the line.
//! After an `=>` it does so only once the statement holds a `{`, so `[⏎() => a⏎]` ends at its `]`,
//! and `[() => a]` takes the code after it out of the page's function too.
//! A statement the compiler reads whole as the page has it, and not as it prints, stays as the page has it.
//! So does one on one line that would wrap to one misread: the compilers differ in which they read whole.

use oxc_allocator::ArenaVec;
use oxc_formatter_core::Document;
use oxc_span::Span;

use super::host_markup::verbatim;
use crate::{
    ast_nodes::AstNodes,
    formatter::{JsFormatter, prelude::*, trivia::format_leading_comments},
    utils::suppressed::FormatSuppressedNode,
};

/// Writes the `export` statement at `span` that `content` prints, or leaves it as written.
/// `parent`: one in a namespace moves with the namespace.
pub fn write<'a>(
    span: Span,
    parent: &AstNodes<'_, 'a>,
    content: impl FnOnce(&mut JsFormatter<'_, 'a>),
    f: &mut JsFormatter<'_, 'a>,
) {
    if !f.context().cuts_exports() || !matches!(parent, AstNodes::Program(_)) {
        content(f);
        return;
    }
    let source = verbatim(span, f);
    let is_whole = is_read_whole(source);
    if !is_whole && source.contains('\n') {
        content(f);
        return;
    }
    let snapshot = f.context().comments().snapshot();
    let elements = f.format_to_vec(content).into_arena_slice();
    let copy = ArenaVec::from_iter_in(elements.iter().cloned(), &f.allocator());
    let document = Document::new(copy, f.session().unsorted_tailwind_classes());
    let printed = document.print(span.size() as usize, f.options().as_print_options());
    if printed.is_ok_and(|printed| {
        let code = printed.as_code().trim_end();
        let code = &code[skip_trivia(code, 0)..];
        is_read_whole(code) || (!is_whole && !code.contains('\n'))
    }) {
        f.write_elements(elements.iter().cloned());
        return;
    }
    f.context_mut().comments_mut().restore(snapshot);
    format_leading_comments(span).fmt(f);
    FormatSuppressedNode(span).fmt(f);
}

/// The compiler ends the `export` statement `code` starts with (after comments) where it ends.
fn is_read_whole(code: &str) -> bool {
    let mut at = skip_trivia(code, 0);
    let rest = code[at..].strip_prefix("export").unwrap_or(&code[at..]).trim_start();
    let rest = rest.strip_prefix("async").map_or(rest, str::trim_start);
    if ["function", "interface"].iter().any(|keyword| rest.starts_with(keyword)) {
        return true;
    }
    let bytes = code.as_bytes();
    let ends = |at: usize| matches!(bytes.get(skip_trivia(code, at)), None | Some(b';'));
    let mut depth = 0_u32;
    let mut parens = 0_u32;
    // The depth of each open `${`, whose code the compiler reads as the code around it
    let mut templates = Vec::new();
    let mut may_end = false;
    let mut holds_arrow = false;
    let mut holds_brace = false;
    // The code before the last token that is no white space, and before the last that is no comment either
    let mut before = "";
    let mut before_comments = "";
    while let Some(&byte) = bytes.get(at) {
        let mut next = at + 1;
        let mut is_comment = false;
        let reads_on = holds_arrow && !holds_brace;
        match byte {
            b'\n' | b';' if reads_on => {}
            b'\n' if depth > 0 => may_end |= parens == 0,
            b'\n' => {
                if !goes_on(before) && !matches!(bytes.get(next), Some(b'&' | b'|')) {
                    return ends(next);
                }
            }
            b';' if depth == 0 => return true,
            b';' => may_end |= parens == 0,
            b'(' | b'[' | b'{' => {
                depth += 1;
                parens += u32::from(byte == b'(');
                holds_brace |= byte == b'{';
            }
            b'}' if templates.last() == Some(&depth) => {
                let (end, opens) = template_text_end(bytes, next);
                next = end;
                if !opens {
                    templates.pop();
                }
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                parens = parens.saturating_sub(u32::from(byte == b')'));
                if depth == 0 && may_end {
                    return ends(next);
                }
            }
            b'>' if before.ends_with('=') => holds_arrow = true,
            b'"' | b'\'' => next = quoted_end(bytes, at),
            b'`' => {
                let (end, opens) = template_text_end(bytes, next);
                next = end;
                if opens {
                    templates.push(depth);
                }
            }
            b'/' if matches!(bytes.get(next), Some(b'/' | b'*')) => {
                next = comment_end(code, at);
                is_comment = true;
            }
            b'/' if starts_regex(before_comments) => next = regex_end(bytes, at),
            _ => {}
        }
        if !byte.is_ascii_whitespace() && next <= code.len() && code.is_char_boundary(next) {
            before = &code[..next];
            if !is_comment {
                before_comments = before;
            }
        }
        at = next;
    }
    !holds_arrow || holds_brace
}

/// A `/` after `before` starts a regular expression.
fn starts_regex(before: &str) -> bool {
    if before.ends_with(|c| "=(,[{!&|?:;>+-*%~^<".contains(c)) {
        return true;
    }
    let is_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.');
    let word = before.rsplit(|c| !is_word(c)).next().unwrap_or_default();
    [
        "await",
        "case",
        "delete",
        "do",
        "else",
        "in",
        "instanceof",
        "new",
        "of",
        "return",
        "throw",
        "typeof",
        "void",
        "yield",
    ]
    .contains(&word)
}

/// The compiler reads on past a line break after `before`.
fn goes_on(before: &str) -> bool {
    let is_assignment =
        before.strip_suffix('=').is_some_and(|before| !before.ends_with(['=', '!', '<', '>']));
    is_assignment || (before.ends_with('&') && !before.ends_with("&&"))
}

/// Past white space and comments.
fn skip_trivia(code: &str, mut at: usize) -> usize {
    let bytes = code.as_bytes();
    loop {
        match bytes.get(at) {
            Some(byte) if byte.is_ascii_whitespace() => at += 1,
            Some(b'/') if matches!(bytes.get(at + 1), Some(b'/' | b'*')) => {
                at = comment_end(code, at);
            }
            _ => return at,
        }
    }
}

fn comment_end(code: &str, at: usize) -> usize {
    let rest = &code[at + 2..];
    let length = if code.as_bytes()[at + 1] == b'/' {
        rest.find('\n')
    } else {
        rest.find("*/").map(|end| end + 2)
    };
    length.map_or(code.len(), |length| at + 2 + length)
}

fn quoted_end(bytes: &[u8], at: usize) -> usize {
    let quote = bytes[at];
    let mut at = at + 1;
    while let Some(&byte) = bytes.get(at) {
        at += if byte == b'\\' { 2 } else { 1 };
        if byte == quote {
            break;
        }
    }
    at.min(bytes.len())
}

fn regex_end(bytes: &[u8], at: usize) -> usize {
    let mut in_class = false;
    let mut at = at + 1;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'[' => in_class = true,
            b']' => in_class = false,
            b'/' if !in_class => return at + 1,
            b'\n' => return at,
            _ => {}
        }
        at += 1;
    }
    at.min(bytes.len())
}

/// Past the text of a template literal at `at`: its `${`, `true`, or its end.
fn template_text_end(bytes: &[u8], mut at: usize) -> (usize, bool) {
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'`' => return (at + 1, false),
            b'$' if bytes.get(at + 1) == Some(&b'{') => return (at + 2, true),
            _ => {}
        }
        at += 1;
    }
    (at.min(bytes.len()), false)
}

#[cfg(test)]
mod tests {
    use super::is_read_whole;

    #[test]
    fn a_statement_is_misread_where_the_compiler_ends_it() {
        for code in [
            "export type P =\n  | A\n  | B;",
            "export type P = A\n  | B;",
            "export type P = Omit<\n  A,\n  \"x\"\n>;",
            "export type P = Partial<{\n  a: 1;\n}>;",
            "export type P = { a: 1; b: 2 } & B;",
            "export type P = A extends B\n  ? C\n  : D;",
            "export const a = b\n  ? 1\n  : 2;",
            "export const a =\n  b &&\n  c;",
            "export const a = b\n  .c()\n  .d();",
            "export const a = {\n  b: 1,\n} as const;",
            "export const a = [\n  1,\n] as const;",
            "export const a =\n  b ==\n  c;",
            "export const {\n  a,\n} = c;",
            "export const a: {\n  b: 1;\n} = c;",
            "// c\nexport type P = A\n  | B",
            "export const a = `${`}`}` +\n  b;",
            "export class A\n  extends B\n{\n  c = 1;\n}",
            "export const a = [() => b];",
            "export const a = f(\n  () => 1,\n);",
            "export const a = (b) => c;",
            "export type P = (() => void)[];",
            "export const a = `${() => 1}`;",
            "export const a = () =>\n  b;",
            "export const a: { b: 1 } = () =>\n  c;",
            "export const a = `x${\n  b\n}`;",
            "export const a = b,\n  c = d;",
        ] {
            assert!(!is_read_whole(code), "{code}");
        }
    }

    #[test]
    fn a_statement_is_whole_where_the_compiler_reads_it_so() {
        for code in [
            "export type P = A | B;",
            "export type P =\n  keyof A;",
            "export type P = A &\n  B & {\n    c: 1;\n  };",
            "export type P = {\n  // it's\n  a: 1;\n};",
            "export type P = A\n| B",
            "export interface P\n  extends A,\n    B {\n  a: 1;\n}",
            "export async function f(\n  a: A,\n): Promise<\n  B\n> {\n  return 1;\n}",
            "export const a = f({\n  b: 1,\n}).c({\n  d: 1,\n});",
            "export const a = (async () => {\n  return [];\n}) satisfies G;",
            "export const a = `\n  b\n` + c;",
            "export const a = /[/\"]\\/{/.test(b) ? 1 : 2;",
            "export const a = {\n  b: 1,\n}; // c",
            "export const a = (async () => {\n  b;\n}) satisfies G<{ a: 1 }>;",
            "export const a = [\n  1,\n]\n",
            "export const prerender = true;",
            "export const a = [\n  () => b,\n];",
            "export const a = { b: () => c };",
            "export const a = f({ b: 1 }, () => c);",
            "export const a = [/* b */ /\\(/, 1];",
            "export const a = (b) => { return /['(]/.test(b) }, c = 1;",
            "export const a = b % /;'/.c;",
            "export const a = `${f(/['`]/)}` + b;",
            "export const a = `x${f({\n  b: 1,\n})}` as C;",
            "export const a = `x\n${b ? /[(]/ : `y${c}`}\ny` as D;",
            "export const a = 1",
        ] {
            assert!(is_read_whole(code), "{code}");
        }
    }
}
