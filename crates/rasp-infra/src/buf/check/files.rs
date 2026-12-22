/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet};

use super::super::locate::{FILE_OPTIONS, PACKAGE};
use super::super::names::{lower_snake_case, quote};
use super::super::option::{Place, is_true};
use super::super::path::{base, extension, parent};
use super::super::unit::string_of;
use super::super::version::stability;
use super::{Analysis, Checker};

const SAME_OPTIONS: &[(&str, &str, i32)] = &[
    ("PACKAGE_SAME_CSHARP_NAMESPACE", "csharp_namespace", 37),
    ("PACKAGE_SAME_GO_PACKAGE", "go_package", 11),
    (
        "PACKAGE_SAME_JAVA_MULTIPLE_FILES",
        "java_multiple_files",
        10,
    ),
    ("PACKAGE_SAME_JAVA_PACKAGE", "java_package", 1),
    ("PACKAGE_SAME_PHP_NAMESPACE", "php_namespace", 41),
    ("PACKAGE_SAME_RUBY_PACKAGE", "ruby_package", 45),
    ("PACKAGE_SAME_SWIFT_PREFIX", "swift_prefix", 39),
];

fn option_value(file: &Analysis<'_, '_>, name: &str) -> String {
    let tokens = file.unit.tokens();
    let found = file.linked.options.iter().find(|option| {
        option.place == Place::File
            && option
                .path
                .ident(tokens)
                .is_some_and(|ident| tokens.text(ident) == name)
    });
    let Some(value) = found.and_then(|option| option.value) else {
        return String::new();
    };
    string_of(tokens, value).unwrap_or_else(|| is_true(tokens, Some(value)).to_string())
}

fn join(values: &BTreeSet<&str>) -> String {
    let list: Vec<&str> = values.iter().copied().collect();
    quote(&list.join(","))
}

impl<'p, 'a> Checker<'p, 'a> {
    pub(super) fn file(&mut self, file: &Analysis<'p, 'a>) {
        let unit = file.unit;
        let name = base(unit.path);
        let suffix = extension(unit.path);
        let stem = name.strip_suffix(suffix).unwrap_or(name);
        let expected = lower_snake_case(stem);
        if self.on("FILE_LOWER_SNAKE_CASE") && stem != expected {
            let name = quote(name);
            let text = format!(
                "Filename {name} should be lower_snake_case{suffix}, such as \"{expected}{suffix}\"."
            );
            self.add(file, "FILE_LOWER_SNAKE_CASE", None, text);
        }
        if self.on("SYNTAX_SPECIFIED") && unit.syntax.is_none() {
            let text = "Files must have a syntax explicitly specified. If no syntax is specified, the file defaults to \"proto2\".";
            self.add(file, "SYNTAX_SPECIFIED", None, text.to_owned());
        }
        let package = unit.package.as_str();
        if package.is_empty() {
            if self.on("PACKAGE_DEFINED") {
                let text = "Files must have a package defined.".to_owned();
                self.add(file, "PACKAGE_DEFINED", None, text);
            }
            return;
        }
        let quoted = quote(package);
        let expected = package.replace('.', "/");
        let dir = parent(unit.path);
        if self.on("PACKAGE_DIRECTORY_MATCH") && dir != expected {
            let text = format!(
                "Files with package {quoted} must be within a directory \"{expected}\" relative to root but were in directory \"{dir}\"."
            );
            self.add(file, "PACKAGE_DIRECTORY_MATCH", Some(PACKAGE), text);
        }
        let parts: Vec<String> = package.split('.').map(lower_snake_case).collect();
        let expected = parts.join(".");
        if self.on("PACKAGE_LOWER_SNAKE_CASE") && package != expected {
            let expected = quote(&expected);
            let text =
                format!("Package name {quoted} should be lower_snake.case, such as {expected}.");
            self.add(file, "PACKAGE_LOWER_SNAKE_CASE", Some(PACKAGE), text);
        }
        if self.on("PACKAGE_VERSION_SUFFIX") && stability(package).is_none() {
            let expected = quote(&format!("{package}.v1"));
            let text = format!(
                "Package name {quoted} should be suffixed with a correctly formed version, such as {expected}."
            );
            self.add(file, "PACKAGE_VERSION_SUFFIX", Some(PACKAGE), text);
        }
    }

    pub(super) fn packages(&mut self, files: &[Analysis<'p, 'a>]) {
        let mut by_dir: BTreeMap<&str, Vec<&Analysis<'p, 'a>>> = BTreeMap::new();
        let mut by_package: BTreeMap<&str, Vec<&Analysis<'p, 'a>>> = BTreeMap::new();
        for file in files {
            by_dir.entry(parent(file.unit.path)).or_default().push(file);
            by_package.entry(&file.unit.package).or_default().push(file);
        }
        if self.on("DIRECTORY_SAME_PACKAGE") {
            for (dir, files) in &by_dir {
                self.same_package(dir, files);
            }
        }
        for (package, files) in &by_package {
            if self.on("PACKAGE_SAME_DIRECTORY") {
                self.same_directory(package, files);
            }
            for (rule, option, number) in SAME_OPTIONS {
                if self.on(rule) {
                    self.same_option(package, files, (rule, option, *number));
                }
            }
        }
    }

    fn same_package(&mut self, dir: &str, files: &[&Analysis<'p, 'a>]) {
        let mut packages: BTreeSet<&str> = files
            .iter()
            .map(|file| file.unit.package.as_str())
            .collect();
        if packages.len() < 2 {
            return;
        }
        let some_without = packages.remove("");
        let list = join(&packages);
        let prefix = match (some_without, packages.len()) {
            (true, 1) => format!("Package {list} and file with no package"),
            (true, _) => format!("Multiple packages {list} and file with no package"),
            (false, _) => format!("Multiple packages {list}"),
        };
        let dir = quote(dir);
        for file in files {
            let text = format!("{prefix} detected within directory {dir}.");
            self.add(file, "DIRECTORY_SAME_PACKAGE", Some(PACKAGE), text);
        }
    }

    fn same_directory(&mut self, package: &str, files: &[&Analysis<'p, 'a>]) {
        let dirs: BTreeSet<&str> = files.iter().map(|file| parent(file.unit.path)).collect();
        if dirs.len() < 2 {
            return;
        }
        let (list, package) = (join(&dirs), quote(package));
        for file in files {
            let text = format!("Multiple directories {list} contain files with package {package}.");
            self.add(file, "PACKAGE_SAME_DIRECTORY", Some(PACKAGE), text);
        }
    }

    fn same_option(
        &mut self,
        package: &str,
        files: &[&Analysis<'p, 'a>],
        option: (&'static str, &str, i32),
    ) {
        let (rule, name, number) = option;
        let values: Vec<String> = files.iter().map(|file| option_value(file, name)).collect();
        let mut unique: BTreeSet<&str> = values.iter().map(String::as_str).collect();
        if unique.len() < 2 {
            return;
        }
        let missing = unique.remove("");
        let (package, list, name) = (quote(package), join(&unique), quote(name));
        let text = if missing {
            format!(
                "Files in package {package} have both values {list} and no value for option {name} and all values must be equal."
            )
        } else {
            format!(
                "Files in package {package} have multiple values {list} for option {name} and all values must be equal."
            )
        };
        for file in files {
            self.add(file, rule, Some(&[FILE_OPTIONS, number]), text.clone());
        }
    }
}
