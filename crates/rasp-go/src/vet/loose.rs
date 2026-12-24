use std::collections::{BTreeMap, HashSet};
use std::slice;

use bumpalo::Bump;

use crate::ast::{Decl, Expr, Spec};
use crate::error::FormatError;
use crate::parser::ParseFailure;

use super::{Finding, Parsed, Platform, Source, check_package, parse};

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

fn declared<'s>(files: &[Parsed<'s>]) -> Vec<&'s str> {
    files
        .iter()
        .flat_map(|source| &source.file.decls)
        .flat_map(names)
        .filter_map(Expr::as_ident)
        .map(|name| name.name)
        .filter(|name| !matches!(*name, "_" | "init"))
        .collect()
}

fn is_declared_once(files: &[Parsed<'_>]) -> bool {
    let mut seen = HashSet::new();
    declared(files).into_iter().all(|name| seen.insert(name))
}

pub(super) fn check(
    platform: &Platform,
    sources: &[Source<'_>],
    mut is_whole: bool,
    findings: &mut Vec<Finding>,
) {
    let arena = Bump::new();
    let mut packages: BTreeMap<String, Vec<Parsed<'_>>> = BTreeMap::new();
    let mut alone = Vec::new();
    for source in sources {
        match parse(&arena, source) {
            Ok(parsed) if platform.compiles(source, &parsed) => {
                let package = packages.entry(parsed.package().to_owned()).or_default();
                package.push(parsed);
            }
            Ok(parsed) => alone.push(parsed),
            Err(failure) => {
                is_whole = false;
                findings.push(refused(source, failure));
            }
        }
    }
    let elsewhere: HashSet<&str> = packages
        .values()
        .chain([&alone])
        .flat_map(|files| declared(files))
        .collect();
    for files in packages.into_values() {
        if is_declared_once(&files) {
            check_package(&files, (!is_whole).then_some(&elsewhere), findings);
        } else {
            alone.extend(files);
        }
    }
    for file in &alone {
        check_package(slice::from_ref(file), Some(&elsewhere), findings);
    }
}

pub(super) fn check_left_out(
    platform: &Platform,
    sources: &[Source<'_>],
    findings: &mut Vec<Finding>,
) {
    if sources
        .iter()
        .all(|source| platform.certainly_compiles(source))
    {
        return;
    }
    let arena = Bump::new();
    let mut elsewhere = HashSet::new();
    let mut left_out = Vec::new();
    for source in sources {
        match parse(&arena, source) {
            Ok(parsed) => {
                elsewhere.extend(declared(slice::from_ref(&parsed)));
                if !platform.compiles(source, &parsed) {
                    left_out.push(parsed);
                }
            }
            Err(failure) if !platform.builds(source) => findings.push(refused(source, failure)),
            Err(_) => {}
        }
    }
    for file in &left_out {
        check_package(slice::from_ref(file), Some(&elsewhere), findings);
    }
}
