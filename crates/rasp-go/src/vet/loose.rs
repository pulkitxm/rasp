use std::collections::{BTreeMap, HashSet};
use std::slice;

use bumpalo::Bump;

use crate::ast::{Decl, Expr, Spec};
use crate::error::FormatError;
use crate::parser::ParseFailure;

use super::{Finding, Parsed, Platform, Source, check_comments, check_package, parse};

const NAME: &str = "compile";

fn refused(source: &Source<'_>, failure: ParseFailure) -> Finding {
    let (line, column, message) = match failure {
        ParseFailure::TooDeep(error) | ParseFailure::Error(FormatError::Syntax(error)) => {
            (error.line, error.column, error.message)
        }
        ParseFailure::Error(error) => (1, 1, error.to_string()),
    };
    Finding {
        file: source.name.to_owned(),
        line: line.max(1),
        column: column.max(1),
        analyzer: NAME,
        message,
    }
}

fn names<'a, 's>(decl: &'a Decl<'s>) -> Vec<&'a Expr<'s>> {
    match decl {
        Decl::Func(decl) if decl.recv.is_some() => Vec::new(),
        Decl::Func(decl) => vec![&decl.name],
        Decl::Gen(decl) => decl
            .specs
            .iter()
            .flat_map(|spec| match spec {
                Spec::Import(_) => Vec::new(),
                Spec::Value(spec) => spec.names.iter().collect(),
                Spec::Type(spec) => vec![&spec.name],
            })
            .collect(),
    }
}

fn is_declared_once(files: &[Parsed<'_>]) -> bool {
    let mut seen = HashSet::new();
    files
        .iter()
        .flat_map(|source| &source.file.decls)
        .flat_map(names)
        .filter_map(Expr::as_ident)
        .filter(|name| !matches!(name.name, "_" | "init"))
        .all(|name| seen.insert(name.name))
}

pub(super) fn check(platform: &Platform, sources: &[Source<'_>], findings: &mut Vec<Finding>) {
    let arena = Bump::new();
    let mut packages: BTreeMap<String, Vec<Parsed<'_>>> = BTreeMap::new();
    for source in sources {
        let is_built = platform.builds(source);
        match parse(&arena, source) {
            Ok(parsed) if is_built => {
                let package = packages.entry(parsed.package().to_owned()).or_default();
                package.push(parsed);
            }
            Ok(parsed) => check_comments(&parsed, findings),
            Err(failure) if is_built => findings.push(refused(source, failure)),
            Err(_) => {}
        }
    }
    for files in packages.values() {
        if is_declared_once(files) {
            check_package(files, findings);
        } else {
            for file in files {
                check_package(slice::from_ref(file), findings);
            }
        }
    }
}
