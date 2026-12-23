use super::classes::is_chained;
use super::finals::is_inferred;
use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::{File, Violation, tree};
use std::cmp::Ordering;

const RULE: Kind = ("LocalVariableDeclarationShouldBeAtStartOfBlock", 3);

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortBy {
    Name,
    Type,
    Nothing,
}

#[derive(Clone, Copy)]
struct Layout {
    before_chained: bool,
    sort_by: SortBy,
    is_case_sensitive: bool,
}

pub(super) fn declarations(options: &mut Options<'_>) -> Check {
    let layout = Layout {
        before_chained: options.flag("requireBeforeThisSuper", true),
        sort_by: sorted_by(options),
        is_case_sensitive: options.flag("caseSensitiveSorting", false),
    };
    Box::new(move |file, found| {
        for (_, node) in file.nodes() {
            if let Data::Block { statements, .. }
            | Data::Case {
                rule: false,
                statements,
                ..
            } = &node.data
            {
                layout.check(file, statements, found);
            }
        }
    })
}

fn sorted_by(options: &mut Options<'_>) -> SortBy {
    match options.given("sortBy").map(str::trim) {
        None | Some("none") => SortBy::Nothing,
        Some("name") => SortBy::Name,
        Some("type") => SortBy::Type,
        Some(_) => {
            options.refuse("sortBy");
            SortBy::Nothing
        }
    }
}

pub(super) fn declarator_span(file: &File<'_>, id: Id) -> Span {
    let (start, end) = tree::declared_span(file, id);
    let init = tree::variable(file, id).and_then(|variable| variable.init);
    (start, init.map_or(end, |init| file.ast[init].end))
}

impl Layout {
    fn check(self, file: &File<'_>, statements: &[Id], found: &mut Vec<Violation>) {
        let last_chained = if self.before_chained {
            None
        } else {
            statements.iter().rposition(|one| is_chained(file, *one))
        };
        let mut at = 0;
        let mut is_start = true;
        let mut previous = None;
        for run in tree::runs(file, statements) {
            let position = at;
            at += run.len();
            let Some(&first) = run.first() else {
                continue;
            };
            if tree::variable(file, first).is_none() {
                is_start &= !self.before_chained && is_chained(file, first);
                continue;
            }
            if is_inferred(file, first) {
                continue;
            }
            let is_start = is_start && last_chained.is_none_or(|last| last < position);
            for &one in run {
                declare(file, one, is_start, found);
            }
            if let Some(previous) = previous.filter(|_| is_start) {
                self.compare(file, previous, first, found);
            }
            previous = Some(first);
        }
    }

    fn compare(self, file: &File<'_>, previous: Id, next: Id, found: &mut Vec<Violation>) {
        let shown = match self.sort_by {
            SortBy::Nothing => return,
            SortBy::Name => "name",
            SortBy::Type => "type",
        };
        let by_type = if self.sort_by == SortBy::Type {
            self.order(&type_name(file, previous), &type_name(file, next))
        } else {
            Ordering::Equal
        };
        let name = |id: Id| tree::variable(file, id).map_or("", |variable| variable.name);
        let order = by_type.then_with(|| self.order(name(previous), name(next)));
        if order == Ordering::Greater {
            let message = format!(
                "The variable `{}` comes before `{}` when ordered by {shown}",
                name(next),
                name(previous)
            );
            report(file, found, RULE, tree::name_span(file, next), message);
        }
    }

    fn order(self, left: &str, right: &str) -> Ordering {
        if self.is_case_sensitive {
            left.encode_utf16().cmp(right.encode_utf16())
        } else {
            folded(left).cmp(folded(right))
        }
    }
}

fn folded(text: &str) -> impl Iterator<Item = char> {
    text.chars().map(|c| {
        let upper = c.to_uppercase().next().unwrap_or(c);
        upper.to_lowercase().next().unwrap_or(upper)
    })
}

fn declare(file: &File<'_>, id: Id, is_start: bool, found: &mut Vec<Violation>) {
    let Some(variable) = tree::variable(file, id) else {
        return;
    };
    let span = declarator_span(file, id);
    let name = variable.name;
    if variable.init.is_some() {
        let message = format!("Local variable `{name}` is declared with initialization");
        report(file, found, RULE, span, message);
    }
    if !is_start {
        let message = format!("Local variable `{name}` is not declared at start of block");
        report(file, found, RULE, span, message);
    }
}

fn type_name(file: &File<'_>, id: Id) -> String {
    let Some(ty) = tree::variable(file, id).and_then(|variable| variable.ty) else {
        return String::new();
    };
    let ty = tree::written_type(file, ty, tree::name_span(file, id).0);
    let types = file.types();
    let (start, end) = tree::span(file, ty);
    let mirror = types.type_of(ty);
    match types.symbol(mirror) {
        Some(symbol) if !types.is_type_variable(mirror) => match symbol.name.strip_suffix("[]") {
            Some(component) => component.to_owned(),
            None => symbol.name,
        },
        _ => file.text(start, end).to_owned(),
    }
}
