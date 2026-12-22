use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AttributeListSyntax, AwaitExprSyntax, CodeBlockSyntax, DeclModifierListSyntax,
    DeclReferenceExprSyntax, FunctionCallExprSyntax, FunctionDeclSyntax, FunctionParameterSyntax,
    FunctionSignatureSyntax, InitializerDeclSyntax, Keyword, LabeledExprSyntax,
    MemberAccessExprSyntax, ReturnStmtSyntax, SuperExprSyntax, Syntax, SyntaxCollection, TokenKind,
    TryExprSyntax,
};

pub const RULE: Rule = Rule::warning("unneeded_override", check);

const REASON: &str = "Remove overridden functions that don't do anything except call their super";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let excluded = options.strings("excluded_methods").unwrap_or_default();
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        let name = function.name().text();
        if excluded.iter().any(|excluded| excluded == name) {
            continue;
        }
        let method = Method {
            node: *function,
            attributes: function.attributes(),
            modifiers: function.modifiers(),
            name,
            signature: function.signature(),
            body: function.body(),
        };
        method.check(file, report);
    }
    if !options.bool("affect_initializers", false) {
        return;
    }
    for initializer in file.nodes::<InitializerDeclSyntax<'_>>() {
        if initializer.optional_mark().is_some()
            || has_modifier(initializer.modifiers(), Keyword::Private)
        {
            continue;
        }
        let method = Method {
            node: *initializer,
            attributes: initializer.attributes(),
            modifiers: initializer.modifiers(),
            name: "init",
            signature: initializer.signature(),
            body: initializer.body(),
        };
        method.check(file, report);
    }
}

struct Method<'a> {
    node: Syntax<'a>,
    attributes: AttributeListSyntax<'a>,
    modifiers: DeclModifierListSyntax<'a>,
    name: &'a str,
    signature: FunctionSignatureSyntax<'a>,
    body: Option<CodeBlockSyntax<'a>>,
}

impl Method<'_> {
    fn check(&self, file: &File<'_>, report: &mut Report<'_, '_>) {
        if !self.is_unneeded() {
            return;
        }
        let start = self.node.start_position();
        report.at(start, REASON);
        let range = self.node.position()..self.node.end_position();
        if file.comments_between(range.start, range.end).is_empty() && !has_semicolon(self.node) {
            report.edit(start, range, "");
        }
    }

    fn is_unneeded(&self) -> bool {
        self.attributes.is_empty()
            && has_modifier(self.modifiers, Keyword::Override)
            && self.super_call().is_some_and(|call| self.forwards(call))
    }

    fn super_call(&self) -> Option<FunctionCallExprSyntax<'_>> {
        let call = plain_call(self.body?.statements().only()?.item())?;
        let called = call
            .called_expression()
            .as_::<MemberAccessExprSyntax<'_>>()?;
        let is_super_call = called.base()?.is::<SuperExprSyntax<'_>>()
            && called.decl_name().base_name().text() == self.name
            && call.trailing_closure().is_none();
        is_super_call.then_some(call)
    }

    fn forwards(&self, call: FunctionCallExprSyntax<'_>) -> bool {
        let parameters = self.signature.parameter_clause().parameters();
        let arguments = call.arguments();
        parameters.len() == arguments.len()
            && parameters
                .iter()
                .zip(arguments.iter())
                .all(|(parameter, argument)| is_forwarded(parameter, argument))
    }
}

fn plain_call(statement: Syntax<'_>) -> Option<FunctionCallExprSyntax<'_>> {
    let mut node = statement;
    loop {
        if let Some(call) = node.as_() {
            return Some(call);
        }
        node = if let Some(statement) = node.as_::<ReturnStmtSyntax<'_>>() {
            *statement.expression()?
        } else if let Some(expression) = node.as_::<AwaitExprSyntax<'_>>() {
            *expression.expression()
        } else {
            let expression = node.as_::<TryExprSyntax<'_>>()?;
            if expression.question_or_exclamation_mark().is_some() {
                return None;
            }
            *expression.expression()
        };
    }
}

fn is_forwarded(parameter: FunctionParameterSyntax<'_>, argument: LabeledExprSyntax<'_>) -> bool {
    let label = Some(parameter.first_name())
        .filter(|name| name.token_kind() != TokenKind::Wildcard)
        .map(|name| name.text());
    let name = parameter
        .second_name()
        .unwrap_or_else(|| parameter.first_name());
    parameter.default_value().is_none()
        && argument.label().map(|label| label.text()) == label
        && argument
            .expression()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .is_some_and(|reference| reference.base_name().text() == name.text())
}

fn has_semicolon(node: Syntax<'_>) -> bool {
    node.next_token()
        .is_some_and(|token| token.token_kind() == TokenKind::Semicolon)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "unneeded_override";

    #[test]
    fn looks_through_effects_and_return() {
        let source = "class A { override func a(b c: Int) { return try await super.a(b: c) } }";
        assert_eq!(positions(RULE, source), [(1, 11)]);
        let source = "class A { override func a() { try? super.a() } }";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn checks_initializers_on_request() {
        let source = "class A { override init() { super.init() } }";
        assert!(positions(RULE, source).is_empty());
        let options = "{affect_initializers: true, excluded_methods: [init]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 11)]);
        let source = "class A { private override init() { super.init() } }";
        assert!(positions_with(RULE, options, source).is_empty());
    }

    #[test]
    fn fix_removes_the_whole_function() {
        let source =
            "class A {\n    override func a() {\n        super.a()\n    }\n\n    func b() {}\n}\n";
        assert_eq!(fixed(RULE, source), "class A {\n\n    func b() {}\n}\n");
    }

    #[test]
    fn fix_keeps_comments_and_separators() {
        for source in [
            "class A {\n    override func a() {\n        super.a() // why\n    }\n}\n",
            "class A { override func a() { super.a() }; func b() {} }\n",
        ] {
            assert_eq!(positions(RULE, source).len(), 1);
            assert_eq!(fixed(RULE, source), source);
        }
    }
}
