use crate::ast::{Data, Id, UnaryOp};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::dataflow::{Dataflow, Entry};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role};

use super::nodes::is_marked_unused;

const RULE: Kind = ("UnusedAssignment", 3);

struct Assigned<'f, 's> {
    file: &'f File<'s>,
    entry: Entry,
}

#[expect(
    clippy::format_push_string,
    reason = "writing into a String would mean discarding a Result"
)]
pub(super) fn unused(options: &mut Options<'_>) -> Check {
    let checks_prefix = options.flag("checkUnusedPrefixIncrement", false);
    let reports_variables = options.flag("reportUnusedVariables", false);
    Box::new(move |file, found| {
        let flow = Dataflow::with_killers(file);
        for (entry, killers) in flow.unused_with_killers(file) {
            let assigned = Assigned { file, entry };
            if !checks_prefix && assigned.is_prefix_step() {
                continue;
            }
            let is_hidden =
                !reports_variables && (assigned.is_initializer() || assigned.is_declaration());
            let is_never_read = match killers.as_slice() {
                [] => !assigned.is_field() && !is_hidden,
                [only] if *only == entry.value => !is_hidden,
                _ => true,
            };
            let reason = assigned.reason(&killers);
            let name = assigned.name();
            if is_never_read && !(reason.is_none() && is_marked_unused(name)) {
                let mut message = format!("{} '{name}' is never used", assigned.subject(&reason));
                if let Some(reason) = reason {
                    message.push_str(&format!(" ({reason})"));
                }
                report(file, found, RULE, assigned.span(entry.value), message);
            }
        }
    })
}

impl Assigned<'_, '_> {
    fn name(&self) -> &str {
        tree::variable(self.file, self.entry.variable).map_or("", |variable| variable.name)
    }

    fn role(&self) -> Role {
        tree::role(self.file, self.entry.variable)
    }

    fn is_field(&self) -> bool {
        !self.entry.is_formal
            && matches!(
                self.role(),
                Role::Field | Role::EnumConstant | Role::RecordComponent
            )
    }

    fn is_declaration(&self) -> bool {
        self.entry.variable == self.entry.value
    }

    fn is_initializer(&self) -> bool {
        !self.is_declaration()
            && tree::parent(self.file, self.entry.value)
                .is_some_and(|above| tree::variable(self.file, above).is_some())
    }

    fn step(&self) -> Option<UnaryOp> {
        let Data::Unary { op, expr } = self.file.data(self.entry.value) else {
            return None;
        };
        let operand = tree::strip(self.file, *expr);
        let is_own = self.file.types().declaration(operand) == Some(self.entry.variable);
        Some(*op).filter(|op| tree::writes(*op) && is_own)
    }

    fn is_prefix_step(&self) -> bool {
        matches!(
            self.step(),
            Some(UnaryOp::PreIncrement | UnaryOp::PreDecrement)
        ) && !tree::parent(self.file, self.entry.value)
            .is_some_and(|above| tree::is_statement(self.file, above))
    }

    fn span(&self, value: Id) -> Span {
        if tree::variable(self.file, value).is_some() {
            tree::declared_span(self.file, value)
        } else {
            tree::location(self.file, value)
        }
    }

    fn reason(&self, killers: &[Id]) -> Option<String> {
        let line = |start: u32| self.file.line(start).to_string();
        match killers {
            [] => None,
            [only] if *only == self.entry.value => {
                (self.role() != Role::ForEach).then(|| "reassigned every iteration".to_owned())
            }
            [only] => Some(format!("overwritten on line {}", line(self.span(*only).0))),
            _ => {
                let mut starts: Vec<u32> = killers.iter().map(|id| self.span(*id).0).collect();
                starts.sort_unstable();
                let mut lines: Vec<String> = starts.into_iter().map(line).collect();
                let last = lines.pop().unwrap_or_default();
                Some(format!(
                    "overwritten on lines {} and {last}",
                    lines.join(", ")
                ))
            }
        }
    }

    #[expect(
        clippy::ref_option,
        reason = "the signature is shared with other callbacks"
    )]
    fn subject(&self, reason: &Option<String>) -> String {
        if self.is_initializer() {
            let kind = if self.is_field() {
                "field initializer for"
            } else {
                "initializer for variable"
            };
            return format!("The {kind}");
        }
        if self.is_declaration() {
            let kind = match self.role() {
                Role::Resource => "resource",
                Role::CatchParameter => "exception parameter",
                Role::ForEach => "loop variable",
                Role::Parameter => "parameter",
                _ => "variable",
            };
            return match reason {
                Some(_) => format!("The initial value of {kind}"),
                None => capitalized(kind),
            };
        }
        let kind = if self.is_field() { "field" } else { "variable" };
        if self.step().is_some() {
            format!("The updated value of {kind}")
        } else {
            format!("The value assigned to {kind}")
        }
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}
