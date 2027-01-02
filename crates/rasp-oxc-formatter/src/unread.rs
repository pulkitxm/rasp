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
    let text = program.source_text;
    let mut constructors = WrongConstructors {
        keys: memmem::find_iter(text.as_bytes(), "constructor")
            .filter(|&at| {
                wrong_word_before(&text[..at]).is_some_and(|word| !is_in_comment(program, word))
            })
            .collect(),
        found: false,
    };
    if !constructors.keys.is_empty() {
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

fn is_in_comment(program: &Program<'_>, at: usize) -> bool {
    program
        .comments
        .iter()
        .any(|comment| (comment.span.start as usize..comment.span.end as usize).contains(&at))
}

fn wrong_word_before(text: &str) -> Option<usize> {
    let mut rest = text.trim_end();
    loop {
        let start = rest.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
        match rest.get(start..) {
            Some("const" | "in" | "out") => return Some(start),
            Some(word) if MODIFIERS.contains(&word) => rest = rest[..start].trim_end(),
            _ => return None,
        }
    }
}

struct WrongConstructors {
    keys: Vec<usize>,
    found: bool,
}

impl<'a> Visit<'a> for WrongConstructors {
    fn visit_method_definition(&mut self, method: &MethodDefinition<'a>) {
        let key = method.key.span().start;
        self.found |= method.kind.is_constructor()
            && method.span.start < key
            && self.keys.contains(&(key as usize));
        walk::walk_method_definition(self, method);
    }
}
