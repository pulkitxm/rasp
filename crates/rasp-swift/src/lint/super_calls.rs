use super::attributes::has_modifier;
use super::file::File;
use super::options::Options;
use crate::syntax::{
    CodeBlockSyntax, FunctionCallExprSyntax, FunctionDeclSyntax, Keyword, MemberAccessExprSyntax,
    SuperExprSyntax, Syntax, SyntaxCollection,
};

const ALL: &str = "*";

pub struct Override<'a> {
    pub name: String,
    pub body: CodeBlockSyntax<'a>,
    pub super_calls: usize,
}

pub fn overrides<'a>(
    file: &File<'a>,
    options: &Options,
    defaults: &[&str],
) -> impl Iterator<Item = Override<'a>> {
    let names = method_names(options, defaults);
    file.nodes::<FunctionDeclSyntax<'_>>()
        .filter(|function| is_instance_override(*function))
        .filter_map(move |function| {
            let name = full_name(function);
            if !names.contains(&name) {
                return None;
            }
            let body = function.body()?;
            Some(Override {
                name,
                body,
                super_calls: count_super_calls(*body, function.name().text()),
            })
        })
}

fn method_names(options: &Options, defaults: &[&str]) -> Vec<String> {
    let excluded = options.strings("excluded").unwrap_or_default();
    let mut names = options
        .strings("included")
        .unwrap_or_else(|| vec![ALL.to_owned()]);
    if names.iter().any(|name| name == ALL) && !excluded.iter().any(|name| name == ALL) {
        names.extend(defaults.iter().map(ToString::to_string));
    }
    names.retain(|name| !excluded.contains(name));
    names
}

fn is_instance_override(function: FunctionDeclSyntax<'_>) -> bool {
    let has = |keyword| has_modifier(function.modifiers(), keyword);
    has(Keyword::Override) && !has(Keyword::Class) && !has(Keyword::Static)
}

fn full_name(function: FunctionDeclSyntax<'_>) -> String {
    let mut name = format!("{}(", function.name().text());
    for parameter in function.signature().parameter_clause().parameters().iter() {
        name.push_str(parameter.first_name().text());
        name.push(':');
    }
    name.push(')');
    name
}

fn count_super_calls(node: Syntax<'_>, name: &str) -> usize {
    let nested: usize = node
        .children()
        .map(|child| count_super_calls(child, name))
        .sum();
    nested + usize::from(is_super_call(node, name))
}

fn is_super_call(node: Syntax<'_>, name: &str) -> bool {
    node.as_::<FunctionCallExprSyntax<'_>>()
        .and_then(|call| call.called_expression().as_::<MemberAccessExprSyntax<'_>>())
        .is_some_and(|access| {
            access
                .base()
                .is_some_and(|base| base.is::<SuperExprSyntax<'_>>())
                && access.decl_name().base_name().text() == name
        })
}
