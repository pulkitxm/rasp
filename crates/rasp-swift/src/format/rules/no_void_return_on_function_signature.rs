use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::syntax::{
    FunctionSignatureSyntax, IdentifierTypeSyntax, Kinds, Syntax, SyntaxCollection, SyntaxKind,
    SyntaxRewriter, TupleTypeSyntax, TypeSyntax,
};

#[derive(Debug)]
pub struct NoVoidReturnOnFunctionSignature<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoVoidReturnOnFunctionSignature<'a> {
    const NAME: &'static str = "NoVoidReturnOnFunctionSignature";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::FunctionSignature]);
    const PROMISE: Promise = Promise::SameWordsBut(&["->", "(", ")", "Void"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(signature) = node.as_::<FunctionSignatureSyntax<'a>>() else {
            return self.visit_children(node);
        };
        match signature.return_clause() {
            Some(return_clause) if is_void(return_clause.type_()) => {
                node.with(FunctionSignatureSyntax::RETURN_CLAUSE, None)
            }
            _ => node,
        }
    }
}

fn is_void(return_type: TypeSyntax<'_>) -> bool {
    if let Some(identifier_type) = return_type.as_::<IdentifierTypeSyntax<'_>>() {
        return identifier_type.name().text() == "Void"
            && identifier_type
                .generic_argument_clause()
                .is_none_or(|clause| clause.arguments().is_empty());
    }
    return_type
        .as_::<TupleTypeSyntax<'_>>()
        .is_some_and(|tuple_type| tuple_type.elements().is_empty())
}

#[cfg(test)]
mod tests {
    use super::NoVoidReturnOnFunctionSignature;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = NoVoidReturnOnFunctionSignature::NAME;

    #[test]
    fn void_returns() {
        assert_exact_formatting(
            RULE,
            r#"func foo() -> () {
}

func test() -> Void{
}

func x() -> Int { return 2 }

let x = { () -> Void in
  print("Hello, world!")
}"#,
            r#"func foo() {
}

func test() {
}

func x() -> Int { return 2 }

let x = { () -> Void in
  print("Hello, world!")
}"#,
        );
    }
}
