/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::ast::{Ast, Data, Id};
use crate::docrefs;
use crate::edit::Replacement;
use crate::format::Parsed;
use crate::text::line_separator;
use crate::text::span;
use std::collections::HashSet;

#[derive(Default)]
struct Used<'s> {
    code: HashSet<&'s str>,
    docs: HashSet<String>,
}

fn collect<'s>(parsed: &Parsed<'s>) -> Used<'s> {
    let mut used = Used::default();
    parsed.ast.walk(parsed.root, &mut |id, _| {
        let data = &parsed.ast[id].data;
        if let Data::Identifier { name } = data {
            _ = used.code.insert(name);
        }
        if let Some(doc) = data.doc() {
            let comment = parsed.lexed.comment(doc);
            let text = span(parsed.source, comment.start, comment.end);
            docrefs::collect(text, &mut used.docs);
        }
        !matches!(data, Data::Import { .. })
    });
    used
}

fn qualified_name(ast: &Ast<'_>, id: Id, out: &mut String) {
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

#[expect(
    clippy::useless_let_if_seq,
    reason = "the statements read in the order they apply"
)]
#[must_use]
pub(crate) fn find(parsed: &Parsed<'_>) -> Vec<Replacement> {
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
    let used = collect(parsed);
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
            let tail = span(parsed.source, node.end as usize, parsed.source.len());
            let rest = tail.trim_start_matches(' ');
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
