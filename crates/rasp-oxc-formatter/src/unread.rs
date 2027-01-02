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
    let mut constructors = WrongConstructors {
        keys: memmem::find_iter(program.source_text.as_bytes(), "constructor")
            .filter(|&at| is_behind_wrong_word(program, at))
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

fn is_behind_wrong_word(program: &Program<'_>, at: usize) -> bool {
    let mut rest = &program.source_text[..at];
    loop {
        rest = rest.trim_end();
        let end = |comment: &Comment| comment.span.end as usize;
        if let Ok(last) = program.comments.binary_search_by_key(&rest.len(), end) {
            rest = &rest[..program.comments[last].span.start as usize];
            continue;
        }
        let head = rest.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        match &rest[head.len()..] {
            "const" | "in" | "out" => return true,
            word if MODIFIERS.contains(&word) => rest = head,
            _ => return false,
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
