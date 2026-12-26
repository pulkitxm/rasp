/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::ast::{Ast, Data, Id};
use crate::docrefs;
use crate::edit::Replacement;
use crate::format::Parsed;
use crate::imports;
use crate::parser::TOO_DEEP;
use crate::text::line_separator;
use crate::token::SyntaxError;
use std::collections::HashSet;

#[derive(Default)]
struct Used<'s> {
    code: HashSet<&'s str>,
    docs: HashSet<String>,
}

fn collect<'s>(parsed: &Parsed<'s>) -> Result<Used<'s>, SyntaxError> {
    let mut too_deep = None;
    let mut used = Used::default();
    parsed.ast.walk(parsed.root, &mut |id, _| {
        let data = &parsed.ast[id].data;
        if let Data::Identifier { name } = data {
            used.code.insert(name);
        }
        if let Some(doc) = data.doc() {
            let comment = parsed.lexed.comments[doc as usize];
            let text = &parsed.source[comment.start as usize..comment.end as usize];
            if !docrefs::collect(text, &mut used.docs) {
                too_deep = Some(comment.start);
            }
        }
        !matches!(data, Data::Import { .. })
    });
    match too_deep {
        Some(offset) => Err(SyntaxError {
            offset,
            message: TOO_DEEP.to_owned(),
        }),
        None => Ok(used),
    }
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

fn may_hold_other_classes(ast: &Ast, import: Id) -> bool {
    let mut from = String::new();
    match &ast[import].data {
        Data::Import {
            is_module, name, ..
        } => match &ast[*name].data {
            Data::MemberSelect { expr, name } if !is_module && *name == "*" => {
                qualified_name(ast, *expr, &mut from);
            }
            _ if *is_module => qualified_name(ast, *name, &mut from),
            _ => return false,
        },
        _ => return false,
    }
    let from = format!("{from}.");
    !["java.", "javax."].iter().any(|own| from.starts_with(own))
}

pub fn find(parsed: &Parsed) -> Result<Vec<Replacement>, SyntaxError> {
    let ast = &parsed.ast;
    let Data::CompilationUnit {
        package, imports, ..
    } = &ast[parsed.root].data
    else {
        return Ok(Vec::new());
    };
    if imports.is_empty() {
        return Ok(Vec::new());
    }
    let mut own_package = None;
    if let Some(Data::Package { name, .. }) = package.map(|package| &ast[package].data) {
        let mut text = String::new();
        qualified_name(ast, *name, &mut text);
        own_package = Some(text);
    }
    let used = collect(parsed)?;
    let separator = line_separator(parsed.source);
    let is_plain = !imports.iter().any(|id| may_hold_other_classes(ast, *id));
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
            let redundant = (qualifier == "java.lang" && (is_plain || name == "*"))
                || own_package.as_ref() == Some(&qualifier);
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
            let comments = &parsed.lexed.comments;
            let inside = comments.partition_point(|comment| comment.start < node.start);
            if let Some(comment) = comments.get(inside)
                && comment.start < node.end
            {
                return Some(Err(SyntaxError {
                    offset: comment.start,
                    message: imports::UNSUPPORTED.to_owned(),
                }));
            }
            Some(Ok(Replacement {
                range: node.start as usize..end,
                text: String::new(),
            }))
        })
        .collect()
}
