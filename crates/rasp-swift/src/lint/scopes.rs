use rustc_hash::FxHashSet;

use super::file::File;
use crate::syntax::{
    AccessorDeclSyntax, CatchClauseSyntax, CatchItemSyntax, ClosureCaptureSyntax,
    ClosureExprSyntax, ClosureParameterSyntax, ClosureShorthandParameterSyntax, ForStmtSyntax,
    FunctionDeclSyntax, FunctionParameterSyntax, GenericParameterSyntax, GuardStmtSyntax,
    IdentifierPatternSyntax, IfExprSyntax, InitializerDeclSyntax, MacroDeclSyntax,
    PatternBindingSyntax, ProtocolDeclSyntax, SubscriptDeclSyntax, SwitchCaseItemSyntax,
    SwitchCaseSyntax, Syntax, SyntaxKind, TokenSyntax, TypeAliasDeclSyntax, VariableDeclSyntax,
    WhileStmtSyntax,
};

pub fn variables_of<'a>(file: &File<'a>) -> FxHashSet<&'a str> {
    let patterns = file.nodes::<IdentifierPatternSyntax<'_>>();
    let shorthands = file.nodes::<ClosureShorthandParameterSyntax<'_>>();
    let closures = file.nodes::<ClosureParameterSyntax<'_>>();
    let functions = file.nodes::<FunctionParameterSyntax<'_>>();
    patterns
        .map(IdentifierPatternSyntax::identifier)
        .chain(shorthands.map(ClosureShorthandParameterSyntax::name))
        .chain(closures.map(|node| node.second_name().unwrap_or(node.first_name())))
        .chain(functions.map(|node| node.second_name().unwrap_or(node.first_name())))
        .map(|name| name.text().trim_matches('`'))
        .collect()
}

pub fn is_local_name(node: Syntax<'_>, name: &str) -> bool {
    node.ancestors_or_self()
        .any(|child| is_introduced_beside(child, name))
}

pub fn is_local_name_in_type(node: Syntax<'_>, name: &str) -> bool {
    node.ancestors_or_self()
        .take_while(|child| child.kind() != SyntaxKind::MemberBlock)
        .any(|child| is_introduced_beside(child, name))
}

pub fn is_declared_around(node: Syntax<'_>, name: &str) -> bool {
    node.ancestors_or_self().any(|child| {
        child.parent().is_some_and(|list| {
            list.kind() == SyntaxKind::CodeBlockItemList
                && is_local_list(list)
                && list
                    .children()
                    .filter(|item| *item != child || !is_guard(*item))
                    .any(|item| declares(item.child(0), name))
        })
    })
}

fn is_guard(item: Syntax<'_>) -> bool {
    item.child(0)
        .is_some_and(|item| item.kind() == SyntaxKind::GuardStmt)
}

pub fn is_conditional_member(node: Syntax<'_>, name: &str) -> bool {
    node.ancestors()
        .filter(|list| list.kind() == SyntaxKind::MemberBlockItemList)
        .flat_map(Syntax::children)
        .filter_map(|item| item.child(0))
        .filter(|member| member.kind() == SyntaxKind::IfConfigDecl)
        .any(|condition| declares_member(condition, name))
}

fn declares_member(node: Syntax<'_>, name: &str) -> bool {
    declared_name(node).is_some_and(|declared| is_named(declared, name))
        || matches!(
            node.kind(),
            SyntaxKind::IfConfigClause
                | SyntaxKind::IfConfigClauseList
                | SyntaxKind::IfConfigDecl
                | SyntaxKind::MemberBlockItem
                | SyntaxKind::MemberBlockItemList
        ) && node.children().any(|child| declares_member(child, name))
}

fn is_introduced_beside(child: Syntax<'_>, name: &str) -> bool {
    let Some(parent) = child.parent() else {
        return false;
    };
    let index = child.index_in_parent();
    let binds = |scope: Option<Syntax<'_>>| scope.is_some_and(|scope| binds(scope, name));
    match parent.kind() {
        SyntaxKind::CodeBlockItemList => {
            is_local_list(parent)
                && siblings_before(child).any(|item| declares(item.child(0), name))
        }
        SyntaxKind::PatternBindingList | SyntaxKind::ConditionElementList => {
            siblings_before(child).any(|sibling| binds(Some(sibling)))
        }
        SyntaxKind::PatternBinding if index == PatternBindingSyntax::ACCESSOR_BLOCK => {
            binds(parent.child(PatternBindingSyntax::PATTERN))
        }
        SyntaxKind::IfExpr if index == IfExprSyntax::BODY => {
            binds(parent.child(IfExprSyntax::CONDITIONS))
        }
        SyntaxKind::WhileStmt if index == WhileStmtSyntax::BODY => {
            binds(parent.child(WhileStmtSyntax::CONDITIONS))
        }
        SyntaxKind::ForStmt
            if matches!(index, ForStmtSyntax::WHERE_CLAUSE | ForStmtSyntax::BODY) =>
        {
            binds(parent.child(ForStmtSyntax::PATTERN))
        }
        SyntaxKind::SwitchCaseItem if index == SwitchCaseItemSyntax::WHERE_CLAUSE => {
            binds(parent.child(SwitchCaseItemSyntax::PATTERN))
        }
        SyntaxKind::SwitchCase if index == SwitchCaseSyntax::STATEMENTS => {
            binds(parent.child(SwitchCaseSyntax::LABEL))
        }
        SyntaxKind::CatchItem if index == CatchItemSyntax::WHERE_CLAUSE => {
            binds(parent.child(CatchItemSyntax::PATTERN))
        }
        SyntaxKind::CatchClause if index == CatchClauseSyntax::BODY => {
            binds(parent.child(CatchClauseSyntax::CATCH_ITEMS))
        }
        SyntaxKind::ClosureExpr if index == ClosureExprSyntax::STATEMENTS => {
            binds(parent.child(ClosureExprSyntax::SIGNATURE))
        }
        SyntaxKind::AccessorDecl if index == AccessorDeclSyntax::BODY => parent
            .as_::<AccessorDeclSyntax<'_>>()
            .and_then(AccessorDeclSyntax::parameters)
            .is_some_and(|parameters| parameters.name().text() == name),
        SyntaxKind::FunctionDecl if index == FunctionDeclSyntax::BODY => {
            binds(parent.child(FunctionDeclSyntax::SIGNATURE))
                || binds(parent.child(FunctionDeclSyntax::GENERIC_PARAMETER_CLAUSE))
        }
        SyntaxKind::InitializerDecl if index == InitializerDeclSyntax::BODY => {
            binds(parent.child(InitializerDeclSyntax::SIGNATURE))
                || binds(parent.child(InitializerDeclSyntax::GENERIC_PARAMETER_CLAUSE))
        }
        SyntaxKind::SubscriptDecl if index == SubscriptDeclSyntax::ACCESSOR_BLOCK => {
            binds(parent.child(SubscriptDeclSyntax::PARAMETER_CLAUSE))
                || binds(parent.child(SubscriptDeclSyntax::GENERIC_PARAMETER_CLAUSE))
        }
        SyntaxKind::MacroDecl if index == MacroDeclSyntax::DEFINITION => {
            binds(parent.child(MacroDeclSyntax::SIGNATURE))
        }
        _ => false,
    }
}

fn is_local_list(list: Syntax<'_>) -> bool {
    list.ancestors()
        .find(|owner| !is_part_of_condition(owner.kind()))
        .is_some_and(|owner| owner.kind() != SyntaxKind::SourceFile)
}

const fn is_part_of_condition(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::CodeBlockItem
            | SyntaxKind::CodeBlockItemList
            | SyntaxKind::IfConfigClause
            | SyntaxKind::IfConfigClauseList
            | SyntaxKind::IfConfigDecl
    )
}

fn siblings_before(node: Syntax<'_>) -> impl Iterator<Item = Syntax<'_>> {
    node.parent()
        .into_iter()
        .flat_map(Syntax::children)
        .take_while(move |sibling| sibling.index_in_parent() < node.index_in_parent())
}

fn declares(item: Option<Syntax<'_>>, name: &str) -> bool {
    let Some(item) = item else {
        return false;
    };
    if let Some(variable) = item.as_::<VariableDeclSyntax<'_>>() {
        return binds(*variable.bindings(), name);
    }
    if let Some(guard) = item.as_::<GuardStmtSyntax<'_>>() {
        return binds(*guard.conditions(), name);
    }
    if is_part_of_condition(item.kind()) {
        return item.children().any(|child| declares(Some(child), name));
    }
    declared_name(item).is_some_and(|declared| is_named(declared, name))
}

fn declared_name(item: Syntax<'_>) -> Option<TokenSyntax<'_>> {
    let name = match item.kind() {
        SyntaxKind::FunctionDecl => item.child(FunctionDeclSyntax::NAME),
        SyntaxKind::ProtocolDecl => item.child(ProtocolDeclSyntax::NAME),
        SyntaxKind::TypeAliasDecl => item.child(TypeAliasDeclSyntax::NAME),
        SyntaxKind::ActorDecl
        | SyntaxKind::ClassDecl
        | SyntaxKind::EnumDecl
        | SyntaxKind::StructDecl => item.child(3),
        _ => None,
    };
    name?.as_()
}

fn binds(node: Syntax<'_>, name: &str) -> bool {
    bound_name(node).is_some_and(|token| is_named(token, name))
        || node
            .children()
            .filter(|child| !opens_scope(*child))
            .any(|child| binds(child, name))
}

fn bound_name(node: Syntax<'_>) -> Option<TokenSyntax<'_>> {
    if let Some(pattern) = node.as_::<IdentifierPatternSyntax<'_>>() {
        return Some(pattern.identifier());
    }
    if let Some(parameter) = node.as_::<FunctionParameterSyntax<'_>>() {
        return Some(parameter.second_name().unwrap_or(parameter.first_name()));
    }
    if let Some(parameter) = node.as_::<ClosureParameterSyntax<'_>>() {
        return Some(parameter.second_name().unwrap_or(parameter.first_name()));
    }
    if let Some(parameter) = node.as_::<ClosureShorthandParameterSyntax<'_>>() {
        return Some(parameter.name());
    }
    if let Some(parameter) = node.as_::<GenericParameterSyntax<'_>>() {
        return Some(parameter.name());
    }
    node.as_::<ClosureCaptureSyntax<'_>>()
        .map(ClosureCaptureSyntax::name)
}

fn opens_scope(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::ClosureExpr
            | SyntaxKind::IfExpr
            | SyntaxKind::SwitchExpr
            | SyntaxKind::AccessorBlock
    )
}

fn is_named(token: TokenSyntax<'_>, name: &str) -> bool {
    token.text().trim_matches('`') == name
}
