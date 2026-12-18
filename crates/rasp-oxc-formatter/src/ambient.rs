use oxc_ast::ast::{Function, FunctionType, Program, VariableDeclaration, VariableDeclarationKind};
use oxc_ast_visit::{Visit, walk};
use oxc_diagnostics::OxcDiagnostic;
use oxc_syntax::scope::ScopeFlags;

const CONTEXT_CHECKS: [&str; 14] = [
    "1036", "1038", "1039", "1040", "1063", "1147", "1183", "1194", "1221", "1222", "1316", "1319",
    "1545", "1546",
];

const MODIFIER_PAIR: &str = "1243";

pub fn prettier_formats(program: &Program<'_>, diagnostics: &[OxcDiagnostic]) -> bool {
    diagnostics.iter().all(|diagnostic| is_context_check(diagnostic, program.source_text))
        && !EstreeRejects::any(program)
}

fn is_context_check(diagnostic: &OxcDiagnostic, source: &str) -> bool {
    if diagnostic.code.scope.as_deref() != Some("TS") {
        return false;
    }
    match diagnostic.code.number.as_deref() {
        Some(MODIFIER_PAIR) => labelled_text(diagnostic, source) == Some("override"),
        Some(code) => CONTEXT_CHECKS.contains(&code),
        None => false,
    }
}

fn labelled_text<'s>(diagnostic: &OxcDiagnostic, source: &'s str) -> Option<&'s str> {
    let label = diagnostic.labels.first()?;
    let start = usize::try_from(label.offset()).ok()?;
    let end = start + usize::try_from(label.len()).ok()?;
    source.get(start..end)
}

#[derive(Default)]
struct EstreeRejects {
    found: bool,
}

impl EstreeRejects {
    fn any(program: &Program<'_>) -> bool {
        let mut visitor = Self::default();
        visitor.visit_program(program);
        visitor.found
    }
}

impl<'a> Visit<'a> for EstreeRejects {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        let declaration = matches!(
            it.r#type,
            FunctionType::FunctionDeclaration | FunctionType::TSDeclareFunction
        );
        let declared = it.declare && (it.body.is_some() || it.r#async || it.generator);
        if declaration && (declared || (it.generator && it.body.is_none())) {
            self.found = true;
            return;
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        let untyped_allowed =
            !matches!(it.kind, VariableDeclarationKind::Let | VariableDeclarationKind::Var);
        if it.declare
            && it.declarations.iter().any(|declarator| {
                declarator.init.is_some()
                    && (!untyped_allowed || declarator.type_annotation.is_some())
            })
        {
            self.found = true;
            return;
        }
        walk::walk_variable_declaration(self, it);
    }
}
