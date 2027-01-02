use std::ops::Range;

use memchr::memmem;
use oxc_ast::ast::{Comment, ImportDeclarationSpecifier, MethodDefinition, Program, Statement};
use oxc_ast_visit::{Visit, walk};
use oxc_span::GetSpan;

const MODIFIERS: [&str; 7] =
    ["abstract", "async", "override", "private", "protected", "public", "static"];

pub fn lost_word(program: &Program<'_>) -> Option<&'static str> {
    if has_from_behind_name(program) {
        return Some(
            "`from` stands behind the name `source` but before the other names of the import",
        );
    }
    let may_lose = memmem::find_iter(program.source_text.as_bytes(), "constructor")
        .any(|at| has_wrong_word(program, 0..at));
    let mut constructors = WrongConstructors { program, found: false };
    if may_lose {
        constructors.visit_program(program);
    }
    constructors.found.then_some("`const`, `in` and `out` cannot stand in front of a constructor")
}

fn has_from_behind_name(program: &Program<'_>) -> bool {
    program.body.iter().any(|statement| {
        let Statement::ImportDeclaration(import) = statement else { return false };
        let Some([ImportDeclarationSpecifier::ImportDefaultSpecifier(name), _, ..]) =
            import.specifiers.as_ref().map(|names| names.as_slice())
        else {
            return false;
        };
        name.local.name == "source"
            && program.source_text[name.span.end as usize..].trim_start().starts_with("from")
    })
}

fn has_wrong_word(program: &Program<'_>, Range { start, mut end }: Range<usize>) -> bool {
    while let Some(words) = program.source_text.get(start..end).map(str::trim_end)
        && !words.is_empty()
    {
        end = start + words.len();
        let comment_end = |comment: &Comment| comment.span.end as usize;
        if let Ok(last) = program.comments.binary_search_by_key(&end, comment_end) {
            end = program.comments[last].span.start as usize;
            continue;
        }
        let head = words.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        match &words[head.len()..] {
            "const" | "in" | "out" => return true,
            word if MODIFIERS.contains(&word) => end = start + head.len(),
            _ => return false,
        }
    }
    false
}

struct WrongConstructors<'a, 'p> {
    program: &'p Program<'a>,
    found: bool,
}

impl<'a> Visit<'a> for WrongConstructors<'a, '_> {
    fn visit_method_definition(&mut self, method: &MethodDefinition<'a>) {
        let start = method.decorators.last().map_or(method.span.start, |last| last.span.end);
        let words = start as usize..method.key.span().start as usize;
        self.found |= method.kind.is_constructor() && has_wrong_word(self.program, words);
        walk::walk_method_definition(self, method);
    }
}
