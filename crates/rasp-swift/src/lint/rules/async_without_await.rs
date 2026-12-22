use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::effects::{function_type, is_untyped_closure_or_nil};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclSyntax, AttributeListSyntax, ClosureExprSyntax, DeclModifierListSyntax,
    ForStmtSyntax, FunctionDeclSyntax, InitializerDeclSyntax, PatternBindingSyntax,
    SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxVisitor, TokenSyntax,
    VariableDeclSyntax, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("async_without_await", check).opt_in();

const REASON: &str = "Declaration should not be async if it doesn't use await";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut finder = Finder {
        scopes: vec![Scope::default()],
        ..Finder::default()
    };
    walk(&mut finder, *file.root);
    for unneeded in finder.found {
        let start = unneeded.keyword.start_position();
        report.at(start, REASON);
        if unneeded.is_removable {
            let end = unneeded.keyword.end_position_before_trailing_trivia();
            let blanks = &file.source[end..];
            let blanks = blanks.len() - blanks.trim_start_matches([' ', '\t']).len();
            report.edit(start, start..end + blanks, "");
        }
    }
}

#[derive(Clone, Copy)]
struct Keyword<'a> {
    keyword: TokenSyntax<'a>,
    is_removable: bool,
}

#[derive(Default)]
struct Scope<'a> {
    keyword: Option<Keyword<'a>>,
    awaits: bool,
}

#[derive(Default)]
struct Finder<'a> {
    scopes: Vec<Scope<'a>>,
    typed_closures: Vec<(Syntax<'a>, Keyword<'a>)>,
    found: Vec<Keyword<'a>>,
}

impl<'a> SyntaxVisitor<'a> for Finder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if opens_scope(node) {
            let keyword = if node.kind() == SyntaxKind::ClosureExpr {
                self.keyword_of_closure(node)
            } else {
                node.parent().and_then(async_keyword)
            };
            self.scopes.push(Scope {
                keyword,
                awaits: false,
            });
        } else if let Some(variable) = node.as_::<VariableDeclSyntax<'_>>() {
            self.follow_constant(variable);
        }
        if awaits(node)
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.awaits = true;
        }
        VisitorContinueKind::VisitChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if opens_scope(node)
            && let Some(scope) = self.scopes.pop()
            && !scope.awaits
        {
            self.found.extend(scope.keyword);
        }
    }
}

impl<'a> Finder<'a> {
    fn keyword_of_closure(&mut self, node: Syntax<'a>) -> Option<Keyword<'a>> {
        let (_, keyword) = self
            .typed_closures
            .pop_if(|(closure, _)| *closure == node)?;
        let is_concurrent = node
            .as_::<ClosureExprSyntax<'_>>()
            .and_then(ClosureExprSyntax::signature)
            .is_some_and(|signature| has_attribute(signature.attributes(), "concurrent"));
        (!is_concurrent).then_some(keyword)
    }

    fn follow_constant(&mut self, variable: VariableDeclSyntax<'a>) {
        if variable.binding_specifier().text() != "let" {
            return;
        }
        let Some(binding) = variable.bindings().only() else {
            return;
        };
        let Some(keyword) = keyword_of_type(binding) else {
            return;
        };
        match first_closure(*binding) {
            Some(closure) => self.typed_closures.push((closure, keyword)),
            None => self.found.push(keyword),
        }
    }
}

fn opens_scope(node: Syntax<'_>) -> bool {
    match node.kind() {
        SyntaxKind::ClosureExpr => true,
        SyntaxKind::CodeBlock => node.parent().is_some_and(|parent| {
            matches!(
                parent.kind(),
                SyntaxKind::FunctionDecl | SyntaxKind::InitializerDecl | SyntaxKind::AccessorDecl
            )
        }),
        _ => false,
    }
}

fn awaits(node: Syntax<'_>) -> bool {
    match node.kind() {
        SyntaxKind::AwaitExpr => true,
        SyntaxKind::ForStmt => node
            .as_::<ForStmtSyntax<'_>>()
            .is_some_and(|iteration| iteration.await_keyword().is_some()),
        SyntaxKind::VariableDecl => node
            .as_::<VariableDeclSyntax<'_>>()
            .is_some_and(|variable| has_modifier(variable.modifiers(), "async")),
        _ => false,
    }
}

fn async_keyword(declaration: Syntax<'_>) -> Option<Keyword<'_>> {
    let (attributes, modifiers, keyword) =
        if let Some(function) = declaration.as_::<FunctionDeclSyntax<'_>>() {
            let effects = function.signature().effect_specifiers()?;
            let keyword = effects.async_specifier()?;
            (function.attributes(), function.modifiers(), keyword)
        } else if let Some(initializer) = declaration.as_::<InitializerDeclSyntax<'_>>() {
            let effects = initializer.signature().effect_specifiers()?;
            let keyword = effects.async_specifier()?;
            if is_in_actor(declaration) {
                return None;
            }
            (initializer.attributes(), initializer.modifiers(), keyword)
        } else {
            let accessor = declaration.as_::<AccessorDeclSyntax<'_>>()?;
            let keyword = accessor.effect_specifiers()?.async_specifier()?;
            let (attributes, modifiers) = owner_of_accessor(accessor)?;
            (attributes, modifiers, keyword)
        };
    let is_needed = has_attribute(attributes, "concurrent") || has_modifier(modifiers, "override");
    (!is_needed).then_some(Keyword {
        keyword,
        is_removable: true,
    })
}

fn is_in_actor(initializer: Syntax<'_>) -> bool {
    initializer
        .ancestors()
        .find(|node| {
            matches!(
                node.kind(),
                SyntaxKind::ActorDecl
                    | SyntaxKind::ClassDecl
                    | SyntaxKind::EnumDecl
                    | SyntaxKind::StructDecl
            )
        })
        .is_some_and(|type_| type_.kind() == SyntaxKind::ActorDecl)
}

fn owner_of_accessor(
    accessor: AccessorDeclSyntax<'_>,
) -> Option<(AttributeListSyntax<'_>, DeclModifierListSyntax<'_>)> {
    accessor.ancestors().find_map(|owner| {
        if let Some(variable) = owner.as_::<VariableDeclSyntax<'_>>() {
            return Some((variable.attributes(), variable.modifiers()));
        }
        let subscript = owner.as_::<SubscriptDeclSyntax<'_>>()?;
        Some((subscript.attributes(), subscript.modifiers()))
    })
}

fn has_modifier(modifiers: DeclModifierListSyntax<'_>, name: &str) -> bool {
    modifiers
        .iter()
        .any(|modifier| modifier.name().text() == name)
}

fn keyword_of_type(binding: PatternBindingSyntax<'_>) -> Option<Keyword<'_>> {
    let type_ = binding.type_annotation()?.type_();
    let keyword = function_type(type_, false)?
        .effect_specifiers()?
        .async_specifier()?;
    if binding.initializer().is_none() && binding.accessor_block().is_none() {
        return None;
    }
    let is_removable = binding
        .initializer()
        .is_some_and(|initializer| is_untyped_closure_or_nil(initializer.value()));
    Some(Keyword {
        keyword,
        is_removable,
    })
}

fn first_closure(binding: Syntax<'_>) -> Option<Syntax<'_>> {
    binding
        .tokens()
        .filter(|token| token.text() == "{")
        .filter_map(|token| token.parent())
        .find(|parent| parent.kind() == SyntaxKind::ClosureExpr)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn skips_initializers_of_actors() {
        assert_marked(
            "async_without_await",
            "",
            "actor A { init() async { } }\nstruct A { init() ↓async { } }",
        );
    }

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(
            fixed(
                "async_without_await",
                "func f() async /* why */ throws { a() }"
            ),
            "func f() /* why */ throws { a() }"
        );
    }

    #[test]
    fn keeps_the_type_of_a_stored_value() {
        assert_eq!(
            fixed("async_without_await", "let a: () async -> Void = b"),
            "let a: () async -> Void = b"
        );
    }
}
