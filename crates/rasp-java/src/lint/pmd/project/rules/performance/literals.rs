use super::support::{builder_arguments, call_on, is_concatenation, string_literal};
use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::{accessed, constructor_call};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::{File, Violation, tree};

const RULE: Kind = ("ConsecutiveLiteralAppends", 3);

struct Counter<'c> {
    most: usize,
    count: usize,
    first: Option<Id>,
    found: &'c mut Vec<Violation>,
}

impl Counter<'_> {
    fn add(&mut self, id: Id) {
        if self.count == 0 {
            self.first = Some(id);
        }
        self.count += 1;
    }

    fn reset(&mut self) {
        self.count = 0;
        self.first = None;
    }

    fn check(&mut self, file: &File<'_>) {
        if let Some(first) = self.first.filter(|_| self.count > self.most) {
            let message = format!(
                "StringBuffer (or StringBuilder).append is called {} consecutive times with literals. Use a single append with a single combined String.",
                self.count
            );
            let span = tree::location(file, first);
            report(file, self.found, RULE, span, message);
        }
    }

    fn end(&mut self, file: &File<'_>) {
        self.check(file);
        self.reset();
    }

    fn invocation(&mut self, file: &File<'_>, id: Id) {
        let Some(args) = builder_arguments(file, id) else {
            return;
        };
        let Some(first) = args.first().map(|arg| tree::strip(file, *arg)) else {
            return;
        };
        if is_concatenation(file, first) {
            self.concatenation(file, first);
            return;
        }
        let is_variable = args.iter().any(|arg| {
            let arg = tree::strip(file, *arg);
            accessed(file, arg).is_some() || names_variable(file, arg)
        });
        let is_result = matches!(file.data(first), Data::MethodInvocation { .. })
            || constructor_call(file, first).is_some();
        if is_variable || is_result {
            self.end(file);
        } else if string_literal(file, first).is_some()
            || matches!(file.data(id), Data::MethodInvocation { .. })
        {
            self.add(first);
        }
    }

    fn concatenation(&mut self, file: &File<'_>, sum: Id) {
        if !names_variable(file, sum) {
            self.add(sum);
            return;
        }
        self.check(file);
        if let Data::Binary { right, .. } = file.data(sum) {
            let right = tree::strip(file, *right);
            if string_literal(file, right).is_some() {
                self.add(right);
            }
        }
    }
}

fn names_variable(file: &File<'_>, id: Id) -> bool {
    !tree::is_boundary(file, id)
        && tree::descendants(file, id, false)
            .into_iter()
            .any(|id| accessed(file, id).is_some())
}

pub fn consecutive(options: &mut Options<'_>) -> Check {
    let most = options.number("threshold", 1);
    if !(1..=10).contains(&most) {
        options.refuse("threshold");
    }
    Box::new(move |file, found| check(file, most, found))
}

fn check(file: &File<'_>, most: usize, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, variable) in tree::variables(file) {
        if variable.enum_constant
            || !types.is_a(id, "java.lang.StringBuffer")
                && !types.is_a(id, "java.lang.StringBuilder")
        {
            continue;
        }
        let mut counter = Counter {
            most,
            count: 0,
            first: None,
            found,
        };
        initializer(file, variable.init, &mut counter);
        usages(file, id, &mut counter);
        counter.check(file);
    }
}

fn initializer(file: &File<'_>, init: Option<Id>, counter: &mut Counter<'_>) {
    let Some(init) = init.map(|init| tree::strip(file, init)) else {
        return;
    };
    let mut created = None;
    file.ast.walk(init, &mut |id, _| {
        if created.is_none() && constructor_call(file, id).is_some() {
            created = Some(id);
        }
        created.is_none() && !tree::is_boundary(file, id)
    });
    let mut next = created;
    while let Some(id) = next {
        counter.invocation(file, id);
        next = call_on(file, id);
    }
}

fn usages(file: &File<'_>, variable: Id, counter: &mut Counter<'_>) {
    let mut last = enclosing_block(file, variable);
    for usage in file.types().usages(variable).iter() {
        let block = enclosing_block(file, *usage);
        let mut next = call_on(file, *usage);
        if next.is_none() {
            counter.end(file);
        }
        while let Some(call) = next {
            if builder_arguments(file, call).is_some() {
                if block != last {
                    counter.end(file);
                }
                counter.invocation(file, call);
                last = block;
            } else {
                counter.end(file);
            }
            next = call_on(file, call);
        }
    }
}

fn enclosing_block(file: &File<'_>, id: Id) -> Option<Id> {
    let mut child = id;
    let mut raw = id;
    for above in file.ancestors(id) {
        let data = file.data(above);
        match data {
            Data::Parenthesized { .. } => {
                raw = above;
                continue;
            }
            Data::If { .. } => return Some(child),
            Data::Try {
                finally: Some(finally),
                ..
            } if *finally == raw => return Some(raw),
            Data::For { .. }
            | Data::ForEach { .. }
            | Data::While { .. }
            | Data::DoWhile { .. }
            | Data::Switch { .. }
            | Data::Catch { .. }
            | Data::Lambda { .. }
            | Data::Case { .. } => return Some(above),
            Data::Method(method) if !method.constructor => return Some(above),
            _ => {}
        }
        child = above;
        raw = above;
    }
    None
}
