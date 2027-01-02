use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxc_ast::ast::Statement;
use oxc_resolver::Resolver;

use super::Source;
use super::value::{Place, plain, with_code};

const TESTS: &[&str] = &[
    "@storybook/",
    "@testing-library/",
    "@jest/globals",
    "vitest",
    "\"jest\"",
];

pub(super) fn is_marked(text: &str) -> bool {
    text.lines().take(40).any(|line| {
        let line = line.trim().trim_end_matches(';');
        matches!(line, "\"use client\"" | "'use client'")
    })
}

fn is_test(source: &Source) -> bool {
    let name = source.rel.rsplit('/').next().unwrap_or_default();
    let has_part = [".test.", ".spec.", ".stories.", ".cy."]
        .iter()
        .any(|part| name.contains(part));
    let has_folder = source
        .rel
        .split('/')
        .any(|part| matches!(part, "__tests__" | "tests" | "test" | ".storybook"));
    has_part || has_folder || TESTS.iter().any(|name| source.text.contains(name))
}

pub(super) fn all(sources: &[Source], resolver: &Resolver) -> HashSet<PathBuf> {
    let mut found: HashSet<PathBuf> = sources
        .iter()
        .filter(|source| is_marked(&source.text) || is_test(source))
        .map(|source| source.path.clone())
        .collect();
    let is_open = |source: &&Source| {
        source.text.contains("NextIntlClientProvider") && !found.contains(&source.path)
    };
    if sources.iter().filter(is_open).count() == 0 {
        return found;
    }
    let texts: HashMap<&Path, &str> = sources
        .iter()
        .map(|source| (source.path.as_path(), source.text.as_str()))
        .collect();
    let mut open: Vec<PathBuf> = found.iter().cloned().collect();
    while let Some(path) = open.pop() {
        let Some(text) = texts.get(path.as_path()) else {
            continue;
        };
        for import in imports(&path, text, resolver) {
            if texts.contains_key(import.as_path()) && found.insert(import.clone()) {
                open.push(import);
            }
        }
    }
    found
}

fn imports(path: &Path, text: &str, resolver: &Resolver) -> Vec<PathBuf> {
    let place = Place {
        path,
        text,
        resolver,
        steps: 0,
    };
    let named = with_code(path, text, |_, program| {
        let sources = program.body.iter().filter_map(|statement| match statement {
            Statement::ImportDeclaration(import) => Some(plain(import.source.value)),
            Statement::ExportFromDeclaration(export) => Some(plain(export.source.value)),
            Statement::ExportAllDeclaration(export) => Some(plain(export.source.value)),
            _ => None,
        });
        sources.collect::<Vec<_>>()
    });
    let named = named.unwrap_or_default().into_iter();
    named.filter_map(|source| place.find(&source)).collect()
}
