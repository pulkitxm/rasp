use memchr::memmem;
use oxc_ast::ast::{ImportDeclarationSpecifier, MethodDefinition, Program, Statement};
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
    let mut constructors = WrongConstructors {
        candidates: memmem::find_iter(program.source_text.as_bytes(), "constructor")
            .filter(|key| comment_around(program, key + 1).is_none())
            .filter_map(|key| Some((wrong_word_before(program, key)?, key)))
            .collect(),
        found: false,
    };
    if !constructors.candidates.is_empty() {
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
            && code_after(program, name.span.end as usize).starts_with("from")
    })
}

fn code_after<'a>(program: &Program<'a>, mut at: usize) -> &'a str {
    loop {
        let rest = program.source_text[at..].trim_start();
        let start = program.source_text.len() - rest.len();
        match program.comments.binary_search_by_key(&start, |comment| comment.span.start as usize) {
            Ok(found) => at = program.comments[found].span.end as usize,
            Err(_) => return rest,
        }
    }
}

fn comment_around(program: &Program<'_>, at: usize) -> Option<usize> {
    let next = program.comments.partition_point(|comment| (comment.span.start as usize) < at);
    let last = program.comments[next.checked_sub(1)?].span;
    (last.end as usize >= at).then_some(last.start as usize)
}

fn wrong_word_before(program: &Program<'_>, key: usize) -> Option<usize> {
    let mut rest = program.source_text[..key].trim_end();
    loop {
        let start = match comment_around(program, rest.len()) {
            Some(start) => start,
            None => {
                let start = rest.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
                match &rest[start..] {
                    "const" | "in" | "out" => return Some(start),
                    word if MODIFIERS.contains(&word) => start,
                    _ => return None,
                }
            }
        };
        rest = rest[..start].trim_end();
    }
}

struct WrongConstructors {
    candidates: Vec<(usize, usize)>,
    found: bool,
}

impl<'a> Visit<'a> for WrongConstructors {
    fn visit_method_definition(&mut self, method: &MethodDefinition<'a>) {
        let start = method.decorators.last().map_or(method.span.start, |last| last.span.end);
        let key = method.key.span().start as usize;
        let candidate = self.candidates.binary_search_by_key(&key, |&(_, at)| at);
        self.found |= method.kind.is_constructor()
            && candidate.is_ok_and(|found| self.candidates[found].0 >= start as usize);
        walk::walk_method_definition(self, method);
    }
}
