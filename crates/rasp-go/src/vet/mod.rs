mod buildtag;
mod calls;
mod directive;
mod loose;
mod methods;
mod names;
mod operands;
mod platform;
mod structtag;
mod tests;
mod unreachable;

use std::collections::HashSet;
use std::thread;

use bumpalo::Bump;

use crate::ast::{Comments, Decl, Expr, File, Spec};
use crate::parser::{self, ParseFailure};
use crate::source::{Lines, Pos};
use crate::{DEEP_STACK, DEEPEST_NESTING, printer};

use names::{Names, Package};
pub use platform::Platform;

#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub name: &'a str,
    pub text: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub analyzer: &'static str,
    pub message: String,
}

struct Parsed<'s> {
    name: &'s str,
    lines: Lines,
    file: File<'s>,
    comments: Comments<'s>,
}

impl Parsed<'_> {
    fn package(&self) -> &str {
        self.file.name.as_ident().map_or("", |name| name.name)
    }

    fn imports_c(&self) -> bool {
        self.file.decls.iter().any(|decl| {
            match decl {
            Decl::Gen(decl) => decl.specs.iter().any(|spec| {
                matches!(spec, Spec::Import(spec) if matches!(spec.path.value, "\"C\"" | "`C`"))
            }),
            Decl::Func(_) => false,
        }
        })
    }

    fn is_test(&self) -> bool {
        self.name.ends_with("_test.go")
    }

    fn is_external_test(&self) -> bool {
        self.is_test() && self.package().ends_with("_test")
    }
}

struct Report<'a, 's> {
    source: &'a Parsed<'s>,
    findings: &'a mut Vec<Finding>,
}

impl<'s> Report<'_, 's> {
    fn add(&mut self, analyzer: &'static str, pos: Pos, message: impl Into<String>) {
        let position = self.source.lines.position(pos);
        self.findings.push(Finding {
            file: self.source.name.to_owned(),
            line: position.line.max(1) as usize,
            column: position.column.max(1) as usize,
            analyzer,
            message: message.into(),
        });
    }

    fn print(&self, expr: &Expr<'s>) -> String {
        printer::print_expr(&self.source.comments, &self.source.lines, expr)
    }
}

fn before_error_marker(line: &str) -> &str {
    line.split_once(" // ERROR ").map_or(line, |(code, _)| code)
}

fn check_comments(source: &Parsed<'_>, findings: &mut Vec<Finding>) {
    let mut report = Report { source, findings };
    buildtag::check(&mut report);
    directive::check(&mut report);
}

fn check_package<'s>(
    files: &[Parsed<'s>],
    elsewhere: Option<&HashSet<&'s str>>,
    findings: &mut Vec<Finding>,
) {
    let package = Package::new(files, elsewhere);
    for index in 0..files.len() {
        check_file(files, index, &package, findings);
    }
}

fn check_file<'p, 's>(
    files: &'p [Parsed<'s>],
    index: usize,
    package: &Package<'p, 's>,
    findings: &mut Vec<Finding>,
) {
    let source = &files[index];
    check_comments(source, findings);
    let names = Names::new(&source.file, package);
    let mut report = Report { source, findings };
    unreachable::check(&names, &mut report);
    structtag::check(files, index, package, &mut report);
    tests::check(package, &mut report);
    calls::check(&names, &mut report);
    operands::check(&names, &mut report);
    methods::check(&names, &mut report);
}

fn is_one_package(files: &[Parsed<'_>]) -> bool {
    files
        .windows(2)
        .all(|pair| pair[0].package() == pair[1].package())
}

fn parse<'s>(arena: &'s Bump, source: &Source<'s>) -> Result<Parsed<'s>, ParseFailure> {
    let parsed = parser::parse_file(arena, source.text, DEEPEST_NESTING)?;
    Ok(Parsed {
        name: source.name,
        lines: parsed.lines,
        file: parsed.file,
        comments: parsed.comments,
    })
}

fn check_directory(
    platform: &Platform,
    sources: &[Source<'_>],
    findings: &mut Vec<Finding>,
) -> bool {
    let arena = Bump::new();
    let mut package = Vec::new();
    let mut external_test = Vec::new();
    let mut ignored = Vec::new();
    for source in sources {
        if source.name.starts_with(['_', '.']) {
            continue;
        }
        let Ok(parsed) = parse(&arena, source) else {
            if platform.builds(source) {
                return false;
            }
            continue;
        };
        if !platform.compiles(source, &parsed) {
            ignored.push(parsed);
        } else if parsed.is_external_test() {
            external_test.push(parsed);
        } else {
            package.push(parsed);
        }
    }
    if package.is_empty() && external_test.is_empty() {
        return true;
    }
    if !is_one_package(&package) || !is_one_package(&external_test) {
        return false;
    }
    for source in &ignored {
        check_comments(source, findings);
    }
    check_package(&package, None, findings);
    check_package(&external_test, None, findings);
    true
}

fn on_deep_stack(check: impl FnOnce(&mut Vec<Finding>) -> bool + Send) -> Option<Vec<Finding>> {
    let mut findings = thread::scope(|scope| {
        let worker = thread::Builder::new()
            .stack_size(DEEP_STACK)
            .spawn_scoped(scope, || {
                let mut findings = Vec::new();
                check(&mut findings).then_some(findings)
            });
        worker.ok()?.join().ok()?
    })?;
    findings.sort();
    findings.dedup();
    Some(findings)
}

#[must_use]
pub fn vet(platform: &Platform, sources: &[Source<'_>]) -> Option<Vec<Finding>> {
    on_deep_stack(|findings| check_directory(platform, sources, findings))
}

#[must_use]
pub fn vet_loose(
    platform: &Platform,
    sources: &[Source<'_>],
    is_whole: bool,
) -> Option<Vec<Finding>> {
    on_deep_stack(|findings| {
        loose::check(platform, sources, is_whole, findings);
        true
    })
}

#[must_use]
pub fn vet_left_out(platform: &Platform, sources: &[Source<'_>]) -> Option<Vec<Finding>> {
    on_deep_stack(|findings| {
        loose::check_left_out(platform, sources, findings);
        true
    })
}
