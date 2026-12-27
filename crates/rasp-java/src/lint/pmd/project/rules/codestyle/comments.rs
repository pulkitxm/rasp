use std::borrow::Cow;

use super::{has_any, list};
use crate::ast::{Class, ClassKind, Data, Id};
use crate::lint::checkstyle::project::{Options, Pattern};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role, Visibility};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation};

const RULE: Kind = ("CommentDefaultAccessModifier", 3);
const IGNORED: &str = "com.google.common.annotations.VisibleForTesting,\
android.support.annotation.VisibleForTesting,\
co.elastic.clients.util.VisibleForTesting,\
org.junit.jupiter.api.AfterAll,\
org.junit.jupiter.api.AfterEach,\
org.junit.jupiter.api.BeforeAll,\
org.junit.jupiter.api.BeforeEach,\
org.junit.jupiter.api.RepeatedTest,\
org.junit.jupiter.api.Test,\
org.junit.jupiter.api.TestFactory,\
org.junit.jupiter.api.TestTemplate,\
org.junit.jupiter.api.extension.RegisterExtension,\
org.junit.jupiter.params.ParameterizedTest,\
org.testng.annotations.Test,\
org.testng.annotations.AfterClass,\
org.testng.annotations.AfterGroups,\
org.testng.annotations.AfterMethod,\
org.testng.annotations.AfterSuite,\
org.testng.annotations.AfterTest,\
org.testng.annotations.BeforeClass,\
org.testng.annotations.BeforeGroups,\
org.testng.annotations.BeforeMethod,\
org.testng.annotations.BeforeSuite,\
org.testng.annotations.BeforeTest";

struct Wanted {
    pattern: Pattern,
    top_level: bool,
    ignored: Vec<String>,
}

pub fn default_access(options: &mut Options<'_>) -> Check {
    let wanted = Wanted {
        pattern: options.pattern("regex", r"\/\*\s*(default|package)\s*\*\/"),
        top_level: options.flag("checkTopLevelTypes", false),
        ignored: list(options, "ignoredAnnotations", IGNORED),
    };
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            match &node.data {
                Data::Class(class) => wanted.class(file, id, class, found),
                Data::Method(method) if !method.compact => {
                    let kind = if method.constructor {
                        "constructor"
                    } else {
                        "method"
                    };
                    if wanted.is_missing(file, id) {
                        describe(file, found, id, kind, &tree::signature(file, method));
                    }
                }
                Data::Variable(field)
                    if tree::role(file, id) == Role::Field
                        && tree::is_first_declarator(file, id)
                        && wanted.is_missing(file, id)
                        && !is_in_value(file, id) =>
                {
                    describe(file, found, id, "field", field.name);
                }
                _ => {}
            }
        }
    })
}

fn describe(file: &File<'_>, found: &mut Vec<Violation>, id: Id, kind: &str, name: &str) {
    let message = format!("Missing commented default access modifier on {kind} '{name}'");
    report(file, found, RULE, tree::name_span(file, id), message);
}

fn is_in_value(file: &File<'_>, field: Id) -> bool {
    tree::enclosing_class(file, field)
        .is_some_and(|class| is_annotated(file, class, &["lombok.Value"]))
}

impl Wanted {
    fn class(&self, file: &File<'_>, id: Id, class: &Class<'_>, found: &mut Vec<Violation>) {
        let kind = match class.kind {
            _ if class.name.is_empty() => return,
            ClassKind::Implicit => return,
            ClassKind::Annotation => "annotation",
            ClassKind::Enum => "enum",
            ClassKind::Record => "record",
            ClassKind::Class | ClassKind::Interface => "class",
        };
        let is_nested = tree::is_nested(file, id);
        let is_checked = is_nested || self.top_level && class.kind != ClassKind::Interface;
        if is_checked && self.is_missing(file, id) {
            let place = if is_nested { "nested" } else { "top-level" };
            describe(file, found, id, &format!("{place} {kind}"), class.name);
        }
    }

    fn is_missing(&self, file: &File<'_>, id: Id) -> bool {
        tree::visibility(file, id) == Visibility::Package
            && !self.is_commented(file, id)
            && !has_any(file, id, &self.ignored)
    }

    fn is_commented(&self, file: &File<'_>, id: Id) -> bool {
        let spans = leading(file, id);
        spans.into_iter().flatten().any(|span| {
            let comments = comments_within(file, span);
            comments.iter().any(|text| self.pattern.is_match(text))
        })
    }
}

fn leading(file: &File<'_>, id: Id) -> [Option<Span>; 2] {
    let (start, end) = tree::span(file, id);
    if tree::method(file, id).is_some_and(|method| method.constructor) {
        return [Some((start, end)), None];
    }
    let Some(modifiers) = tree::modifiers(file, id) else {
        return [None, None];
    };
    let written = tree::span(file, modifiers);
    if written.0 >= written.1 {
        return [Some((start, start)), None];
    }
    [Some(written), after_modifiers(file, id)]
}

fn after_modifiers(file: &File<'_>, id: Id) -> Option<Span> {
    let whole = |list: &[Id]| {
        let (first, last) = (list.first()?, list.last()?);
        let open = file.previous(tree::span(file, *first).0)?;
        Some((open.start, closing(file, *last)?))
    };
    let own = |ty: Id| Some(tree::span(file, ty));
    match file.data(id) {
        Data::Variable(field) => own(tree::written_type(
            file,
            field.ty?,
            tree::name_span(file, id).0,
        )),
        Data::Method(method) => whole(&method.type_params).or_else(|| {
            let ty = method.return_type?;
            own(tree::written_type(file, ty, tree::name_span(file, id).0))
        }),
        Data::Class(class) => {
            let next = file.next(tree::name_span(file, id).1)?;
            let end = |list: &[Id]| Some(tree::span(file, *list.last()?).1);
            let end = (class.type_params.last())
                .and_then(|last| closing(file, *last))
                .or_else(|| after_components(file, class, next.start))
                .or_else(|| end(class.extends.as_slice()))
                .or_else(|| end(&class.implements))
                .or_else(|| end(&class.permits))
                .unwrap_or(file.ast[id].end);
            Some((next.start, end))
        }
        _ => None,
    }
}

fn closing(file: &File<'_>, last: Id) -> Option<u32> {
    Some(file.next(tree::span(file, last).1)?.end)
}

fn after_components(file: &File<'_>, class: &Class<'_>, open: u32) -> Option<u32> {
    if class.kind != ClassKind::Record {
        return None;
    }
    let last = class.record_components.last();
    let from = last.map_or(open + 1, |last| tree::span(file, *last).1);
    Some(file.next(from)?.end)
}

fn comments_within<'s>(file: &File<'s>, (start, end): Span) -> Vec<Cow<'s, str>> {
    let from = file.previous(start).map_or(0, |token| token.end);
    let last = file.previous(end).map_or(start, |token| token.start);
    let to = last.max(start);
    let comments = &file.lexed.comments;
    let first = comments.partition_point(|comment| comment.start < from);
    let inside = comments
        .iter()
        .skip(first)
        .take_while(|comment| comment.start < to);
    inside
        .map(|comment| with_line_end(file, comment.start, comment.end))
        .collect()
}

fn with_line_end<'s>(file: &File<'s>, start: u32, end: u32) -> Cow<'s, str> {
    let text = file.text(start, end);
    let ends_a_line =
        text.starts_with("//") && (end as usize) < file.source.len() && !text.ends_with('\n');
    if ends_a_line {
        format!("{}\n", text.trim_end_matches('\r')).into()
    } else {
        text.into()
    }
}
