//! `export` statements of an Astro page's frontmatter, for the compiler of Astro 6 and older ([`crate::JsEmbeddedIn::cuts_exports`]).
//!
//! It moves each one out of the page's function, and looks for its end with a tokenizer, not a parser.
//! After a line break or a `;` outside `()` it takes the statement to end where no bracket is open,
//! so `export type Props = Omit<A, "b">` works on one line and is cut in two where `Omit<` ends the line.
//! A statement the compiler reads whole as the page has it, and not as it prints, stays as the page has it.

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
    if !f.context().cuts_exports()
        || !matches!(parent, AstNodes::Program(_))
        || is_cut(verbatim(span, f))
    {
        content(f);
        return;
    }
    let snapshot = f.context().comments().snapshot();
    let elements = f.format_to_vec(content).into_arena_slice();
    let copy = ArenaVec::from_iter_in(elements.iter().cloned(), &f.allocator());
    let document = Document::new(copy, f.session().unsorted_tailwind_classes());
    let printed = document.print(span.size() as usize, f.options().as_print_options());
    if printed.is_ok_and(|printed| !is_cut(printed.as_code())) {
        f.write_elements(elements.iter().cloned());
        return;
    }
    f.context_mut().comments_mut().restore(snapshot);
    format_leading_comments(span).fmt(f);
    FormatSuppressedNode(span).fmt(f);
}

/// The compiler ends the `export` statement `code` starts with (after comments) before its end.
fn is_cut(code: &str) -> bool {
    let mut at = skip_trivia(code, 0);
    let rest = code[at..].strip_prefix("export").unwrap_or(&code[at..]).trim_start();
    let rest = rest.strip_prefix("async").map_or(rest, str::trim_start);
    if ["function", "interface"].iter().any(|keyword| rest.starts_with(keyword)) {
        return false;
    }
    let bytes = code.as_bytes();
    let ends = |at: usize| matches!(bytes.get(skip_trivia(code, at)), None | Some(b';'));
    let mut depth = 0_u32;
    let mut parens = 0_u32;
    let mut may_end = false;
    // The code before the last token that is no white space
    let mut before = "";
    while let Some(&byte) = bytes.get(at) {
        let mut next = at + 1;
        match byte {
            b'\n' if depth > 0 => may_end |= parens == 0,
            b'\n' => {
                if !goes_on(before) && !matches!(bytes.get(next), Some(b'&' | b'|')) {
                    return !ends(next);
                }
            }
            b';' if depth == 0 => return false,
            b';' => may_end |= parens == 0,
            b'(' | b'[' | b'{' => {
                depth += 1;
                parens += u32::from(byte == b'(');
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                parens = parens.saturating_sub(u32::from(byte == b')'));
                if depth == 0 && may_end {
                    return !ends(next);
                }
            }
            b'"' | b'\'' => next = quoted_end(bytes, at),
            b'`' => next = template_end(code, at),
            b'/' if matches!(bytes.get(next), Some(b'/' | b'*')) => next = comment_end(code, at),
            b'/' if before.ends_with(|c| "=(,[{!&|?:;>".contains(c)) => next = regex_end(bytes, at),
            _ => {}
        }
        if !byte.is_ascii_whitespace() && next <= code.len() && code.is_char_boundary(next) {
            before = &code[..next];
        }
        at = next;
    }
    false
}

/// The compiler reads on past a line break after `before`.
fn goes_on(before: &str) -> bool {
    let is_assignment =
        before.strip_suffix('=').is_some_and(|before| !before.ends_with(['=', '!', '<', '>']));
    is_assignment || before.ends_with("=>") || (before.ends_with('&') && !before.ends_with("&&"))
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

/// Past a template literal, with those in its `${}`.
fn template_end(code: &str, at: usize) -> usize {
    let bytes = code.as_bytes();
    let mut open = vec![None];
    let mut at = at + 1;
    while let (Some(&byte), Some(&braces)) = (bytes.get(at), open.last()) {
        let mut next = at + 1;
        match (braces, byte) {
            (None, b'\\') => next += 1,
            (None, b'`') | (Some(0), b'}') => {
                open.pop();
            }
            (None, b'$') if bytes.get(next) == Some(&b'{') => {
                open.push(Some(0_u32));
                next += 1;
            }
            (Some(_), b'`') => open.push(None),
            (Some(_), b'"' | b'\'') => next = quoted_end(bytes, at),
            (Some(depth), b'{') => *open.last_mut().unwrap_or(&mut None) = Some(depth + 1),
            (Some(depth), b'}') => *open.last_mut().unwrap_or(&mut None) = Some(depth - 1),
            _ => {}
        }
        at = next;
    }
    at.min(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::is_cut;

    #[test]
    fn a_statement_is_cut_where_the_compiler_ends_it() {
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
        ] {
            assert!(is_cut(code), "{code}");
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
            "export const a = () =>\n  b;",
            "export const a = [\n  1,\n]\n",
            "export const prerender = true;",
            "export const a = 1",
        ] {
            assert!(!is_cut(code), "{code}");
        }
    }
}
