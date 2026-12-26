use std::collections::{BTreeMap, HashSet};
use std::slice;

use bumpalo::Bump;

use crate::ast::{Decl, Expr, Spec};
use crate::error::FormatError;
use crate::parser::ParseFailure;

use super::names::Package;
use super::platform::is_never_built;
use super::{Finding, Parsed, Platform, Source, check_file, check_package, parse};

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

fn repeated<'s>(files: &[Parsed<'s>]) -> HashSet<&'s str> {
    let mut seen = HashSet::new();
    let mut names = declared(files);
    names.retain(|name| !seen.insert(*name));
    names.into_iter().collect()
}

pub(super) fn check(platform: &Platform, sources: &[Source<'_>], findings: &mut Vec<Finding>) {
    let arena = Bump::new();
    let mut is_whole = true;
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
                if !is_never_built(source) {
                    findings.push(refused(source, failure));
                }
            }
        }
    }
    let elsewhere: HashSet<&str> = packages
        .values()
        .chain([&alone])
        .flat_map(|files| declared(files))
        .collect();
    for files in packages.into_values() {
        let repeated = repeated(&files);
        if repeated.is_empty() {
            check_package(&files, (!is_whole).then_some(&elsewhere), findings);
            continue;
        }
        let shared = Package::new(&files, Some(&elsewhere)).without(&repeated);
        for index in 0..files.len() {
            let package = Package::beside(&files, index, &shared);
            check_file(&files, index, &package, findings);
        }
    }
    let vetted = |file: &&Parsed<'_>| !file.name.starts_with(['_', '.']);
    for file in alone.iter().filter(vetted) {
        check_package(slice::from_ref(file), Some(&elsewhere), findings);
    }
}
