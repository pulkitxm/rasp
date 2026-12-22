/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::ast::{Ast, Data, Id};
use crate::docrefs;
use crate::edit::Replacement;
use crate::format::Parsed;
use crate::text::line_separator;
use std::collections::HashSet;

#[derive(Default)]
struct Used<'s> {
    code: HashSet<&'s str>,
    docs: HashSet<String>,
}

fn collect<'s>(parsed: &Parsed<'s>, id: Id, used: &mut Used<'s>) {
    let node = &parsed.ast[id];
    match &node.data {
        Data::Import { .. } => return,
        Data::Identifier { name } => {
            used.code.insert(name);
        }
        _ => {}
    }
    if let Some(doc) = node.data.doc() {
        let comment = parsed.lexed.comments[doc as usize];
        let text = &parsed.source[comment.start as usize..comment.end as usize];
        docrefs::collect(text, &mut used.docs);
    }
    node.data
        .children(&mut |child| collect(parsed, child, used));
}

fn qualified_name(ast: &Ast, id: Id, out: &mut String) {
    match &ast[id].data {
        Data::MemberSelect { expr, name } => {
            qualified_name(ast, *expr, out);
            out.push('.');
            out.push_str(name);
        }
        Data::Identifier { name } => out.push_str(name),
        _ => {}
    }
}

#[must_use]
pub fn find(parsed: &Parsed) -> Vec<Replacement> {
    let ast = &parsed.ast;
    let Data::CompilationUnit {
        package, imports, ..
    } = &ast[parsed.root].data
    else {
        return Vec::new();
    };
    if imports.is_empty() {
        return Vec::new();
    }
    let mut own_package = None;
    if let Some(Data::Package { name, .. }) = package.map(|package| &ast[package].data) {
        let mut text = String::new();
        qualified_name(ast, *name, &mut text);
        own_package = Some(text);
    }
    let mut used = Used::default();
    collect(parsed, parsed.root, &mut used);
    let separator = line_separator(parsed.source);
    imports
        .iter()
        .filter_map(|id| {
            let node = &ast[*id];
            let Data::Import {
                is_module: false,
                name,
                ..
            } = node.data
            else {
                return None;
            };
            let Data::MemberSelect { expr, name } = ast[name].data else {
                return None;
            };
            let mut qualifier = String::new();
            qualified_name(ast, expr, &mut qualifier);
            let redundant = qualifier == "java.lang" || own_package.as_ref() == Some(&qualifier);
            if !redundant && (name == "*" || used.code.contains(name) || used.docs.contains(name)) {
                return None;
            }
            let rest = parsed.source[node.end as usize..].trim_start_matches(' ');
            let mut end = parsed.source.len() - rest.len();
            if rest.is_empty() {
                end = node.end as usize;
            }
            if rest.len() > separator.len() && rest.starts_with(separator) {
                end += separator.len();
            }
            Some(Replacement {
                range: node.start as usize..end,
                text: String::new(),
            })
        })
        .collect()
}
