use super::Rule;
use crate::lint::code_lines::{Body, CodeLines};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclSyntax, CodeBlockSyntax, DeinitializerDeclSyntax, FunctionDeclSyntax,
    InitializerDeclSyntax, SubscriptDeclSyntax, SyntaxKind, SyntaxNode, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("function_body_length", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(50, Some(100));
    let lines = CodeLines::new(file);
    for body in bodies(file) {
        body.check(file, &lines, levels, report);
    }
}

fn bodies<'a>(file: &File<'a>) -> impl Iterator<Item = Body<'a>> {
    let functions = file
        .nodes::<FunctionDeclSyntax<'_>>()
        .filter_map(|node| body("Function", node.func_keyword(), node.body()));
    let initializers = file
        .nodes::<InitializerDeclSyntax<'_>>()
        .filter_map(|node| body("Initializer", node.init_keyword(), node.body()));
    let deinitializers = file
        .nodes::<DeinitializerDeclSyntax<'_>>()
        .filter_map(|node| body("Deinitializer", node.deinit_keyword(), node.body()));
    let subscripts = file
        .nodes::<SubscriptDeclSyntax<'_>>()
        .filter_map(getter_of_subscript);
    let accessors = file
        .nodes::<AccessorDeclSyntax<'_>>()
        .filter(|node| is_in_subscript(*node))
        .filter_map(|node| body("Accessor", node.accessor_specifier(), node.body()));
    functions
        .chain(initializers)
        .chain(deinitializers)
        .chain(subscripts)
        .chain(accessors)
}

fn body<'a>(
    kind: &'static str,
    keyword: TokenSyntax<'a>,
    block: Option<CodeBlockSyntax<'a>>,
) -> Option<Body<'a>> {
    Some(Body {
        kind,
        keyword,
        block: block?.syntax(),
    })
}

fn getter_of_subscript(subscript: SubscriptDeclSyntax<'_>) -> Option<Body<'_>> {
    let block = subscript.accessor_block()?;
    (block.accessors().kind() == SyntaxKind::CodeBlockItemList).then(|| Body {
        kind: "Subscript",
        keyword: subscript.subscript_keyword(),
        block: block.syntax(),
    })
}

fn is_in_subscript(accessor: AccessorDeclSyntax<'_>) -> bool {
    accessor
        .ancestors()
        .nth(2)
        .is_some_and(|node| node.kind() == SyntaxKind::SubscriptDecl)
}
