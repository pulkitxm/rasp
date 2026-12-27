use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::calls::{Calls, Repeat};
use super::names::{MAX_KNOWN, Names};
use super::project::{Project, is_document, is_run};
use super::{Report, UNKNOWN_ATTRIBUTE, UNKNOWN_REFERENCE, places};
use crate::hcl::ast::{Block, ExprKind, Link, Part, Step};
use crate::text::Span;
use crate::tflint::Severity;
use crate::tflint::eval::{Evaluator, Scope};
use crate::tflint::expression::Reference;
use crate::tflint::module::Module;

const RESERVED: &[&str] = &[
    "action",
    "arg",
    "caller",
    "count",
    "each",
    "lazy",
    "list",
    "path",
    "self",
    "template",
    "terraform",
    "tofu",
];

const MODES: &[&str] = &["resource", "data source", "ephemeral resource"];

type Instances<'a> = HashMap<&'a str, Option<Repeat>>;

fn declare<'a>(known: &mut Instances<'a>, name: &'a str, repeat: Repeat) {
    _ = known
        .entry(name)
        .and_modify(|repeat| *repeat = None)
        .or_insert(Some(repeat));
}

#[derive(Default)]
struct Declared<'a> {
    modules: Instances<'a>,
    objects: HashMap<(&'static str, &'a str), Instances<'a>>,
    outputs: HashMap<&'a str, HashSet<&'a str>>,
}

const fn mode(kind: &str) -> Option<&'static str> {
    match kind.as_bytes() {
        b"resource" => Some("resource"),
        b"data" => Some("data source"),
        b"ephemeral" => Some("ephemeral resource"),
        _ => None,
    }
}

impl<'a> Declared<'a> {
    fn new(module: &Module<'_, 'a>, calls: &Calls<'_, '_, 'a>) -> Self {
        let mut declared = Self::default();
        for unit in module.units() {
            if unit.block.name.text == "module" {
                declare(&mut declared.modules, unit.label(0), Repeat::of(unit));
            }
            declared.object(unit.block, Repeat::of(unit));
            for (_, block) in &unit.blocks {
                if unit.block.name.text == "check" {
                    declared.object(block, Repeat::Once);
                }
            }
        }
        for (name, call) in calls {
            let outputs = call.child.all("output").map(|unit| unit.label(0));
            _ = declared.outputs.insert(name, outputs.collect());
        }
        declared
    }

    fn object(&mut self, block: &Block<'a>, repeat: Repeat) {
        if let Some(mode) = mode(block.name.text)
            && let [kind, name] = &block.labels[..]
        {
            let known = self.objects.entry((mode, kind.text)).or_default();
            declare(known, name.text, repeat);
        }
    }
}

pub(super) fn declared(module: &Module<'_, '_>) -> HashSet<String> {
    let scope = module.open_scope();
    let declared = Declared::new(module, &HashMap::new());
    let mut names: HashSet<String> = declared
        .modules
        .keys()
        .map(|name| format!("module.{name}"))
        .collect();
    names.extend(scope.variables.keys().map(|name| format!("var.{name}")));
    names.extend(scope.locals.keys().map(|name| format!("local.{name}")));
    for ((mode, kind), objects) in &declared.objects {
        names.extend(objects.keys().map(|name| address(mode, kind, name)));
    }
    names
}

fn address(mode: &str, kind: &str, name: &str) -> String {
    match mode {
        "data source" => format!("data.{kind}.{name}"),
        "ephemeral resource" => format!("ephemeral.{kind}.{name}"),
        _ => format!("{kind}.{name}"),
    }
}

fn is_extra(step: &Step<'_>, is_module: bool) -> bool {
    match step {
        Step::LegacyIndex(_) => true,
        Step::Index(key) => match &key.kind {
            ExprKind::Number(_) => true,
            ExprKind::Template(text) => {
                !is_module
                    && text
                        .parts
                        .iter()
                        .all(|part| matches!(part, Part::Literal(_)))
            }
            _ => false,
        },
        Step::Attribute(_) | Step::AttributeSplat | Step::FullSplat => false,
    }
}

struct Unknown {
    file: usize,
    span: Span,
    address: String,
    has_others: bool,
    message: String,
    severity: Severity,
}

struct Check<'c, 'r, 'q, 'm, 'a> {
    report: &'r mut Report<'q, 'm, 'a>,
    calls: &'c Calls<'c, 'm, 'a>,
    scope: &'c Scope<'c, 'a>,
    declared: Declared<'a>,
    evaluator: Evaluator<'c, 'a>,
    names: Names,
    unknown: Vec<Unknown>,
}

pub(super) fn check<'c, 'm, 'a>(
    report: &mut Report<'_, 'm, 'a>,
    calls: &'c Calls<'c, 'm, 'a>,
    scope: &'c Scope<'c, 'a>,
    (project, dir): (&Project, &Path),
) {
    let module = report.module;
    let mut check = Check {
        declared: Declared::new(module, calls),
        report,
        calls,
        scope,
        evaluator: Evaluator::new(Some(scope)),
        names: Names::default(),
        unknown: Vec::new(),
    };
    places::each(module, &mut |file, found, severity| {
        check.report.severity = severity;
        check.reference(file, &found);
    });
    let unknown = check.unknown;
    if unknown.is_empty() {
        return;
    }
    let is_whole = project.is_called(dir);
    let is_part = !is_whole && (is_document(dir) || project.is_linked(dir));
    let is_run = is_run(module);
    for unknown in unknown {
        let is_object = !["var.", "local.", "module."]
            .iter()
            .any(|prefix| unknown.address.starts_with(prefix));
        let is_known_kind = unknown.has_others || (is_object && is_run);
        if is_whole
            || (!is_part && is_known_kind && !project.is_declared_above(dir, &unknown.address))
        {
            report.severity = unknown.severity;
            report.add(
                UNKNOWN_REFERENCE,
                unknown.file,
                unknown.span,
                unknown.message,
            );
        }
    }
}

fn few<'n>(known: impl Iterator<Item = &'n str>) -> Vec<&'n str> {
    known.take(MAX_KNOWN + 1).collect()
}

fn attribute<'a>(steps: &[Link<'a>], at: usize) -> Option<(&'a str, usize)> {
    match steps.get(at)? {
        Link {
            step: Step::Attribute(name),
            end,
        } => Some((name.text, *end)),
        _ => None,
    }
}

impl<'a> Check<'_, '_, '_, '_, 'a> {
    fn unknown(
        &mut self,
        (file, span): (usize, Span),
        (noun, address, name): (&str, String, &str),
        known: &[&str],
    ) {
        let near = self.names.near(name, known.iter().copied());
        let shown = match noun {
            "variable" | "local value" | "module" => name,
            _ => &address,
        };
        self.unknown.push(Unknown {
            file,
            span,
            has_others: !known.is_empty(),
            message: format!("the {noun} `{shown}` is not declared{near}"),
            address,
            severity: self.report.severity,
        });
    }

    fn reference(&mut self, file: usize, found: &Reference<'_, 'a>) {
        let Some((name, end)) = attribute(found.steps, 0) else {
            return;
        };
        let place = (file, Span::new(found.base.start, end));
        match found.root {
            "var" if !self.scope.variables.contains_key(name) => {
                let known = few(self.scope.variables.keys().map(String::as_str));
                self.unknown(place, ("variable", format!("var.{name}"), name), &known);
            }
            "local" if !self.scope.locals.contains_key(name) => {
                let known = few(self.scope.locals.keys().copied());
                self.unknown(
                    place,
                    ("local value", format!("local.{name}"), name),
                    &known,
                );
            }
            "var" | "local" => self.attributes(file, found),
            "module" if !self.declared.modules.contains_key(name) => {
                let known = few(self.declared.modules.keys().copied());
                self.unknown(place, ("module", format!("module.{name}"), name), &known);
            }
            "module" => self.output(place, found, name),
            "data" => self.object(file, found, "data source"),
            "ephemeral" => self.object(file, found, "ephemeral resource"),
            "resource" => self.object(file, found, "resource"),
            root if RESERVED.contains(&root) => {}
            root => {
                let rest = found.steps.get(1..).unwrap_or_default();
                self.named(place, "resource", (root, name), rest);
            }
        }
    }

    fn object(&mut self, file: usize, found: &Reference<'_, 'a>, mode: &'static str) {
        if let (Some((kind, _)), Some((name, end))) =
            (attribute(found.steps, 0), attribute(found.steps, 1))
        {
            let span = Span::new(found.base.start, end);
            let rest = found.steps.get(2..).unwrap_or_default();
            self.named((file, span), mode, (kind, name), rest);
        }
    }

    fn named(
        &mut self,
        place: (usize, Span),
        mode: &'static str,
        (kind, name): (&'a str, &'a str),
        rest: &[Link<'a>],
    ) {
        let known = self.declared.objects.get(&(mode, kind));
        if let Some(repeat) = known.and_then(|known| known.get(name)).copied() {
            self.index(place, &address(mode, kind, name), repeat, rest);
            return;
        }
        let known = few(known.into_iter().flat_map(HashMap::keys).copied());
        let mut others = MODES.iter().filter(|other| **other != mode);
        let other = others.find(|other| {
            let objects = self.declared.objects.get(&(**other, kind));
            objects.is_some_and(|objects| objects.contains_key(name))
        });
        self.unknown(place, (mode, address(mode, kind, name), name), &known);
        if let (Some(other), Some(unknown)) = (other, self.unknown.last_mut()) {
            let hint = address(other, kind, name);
            unknown.message = format!(
                "the {mode} `{}` is not declared. Did you mean `{hint}`?",
                unknown.address
            );
        }
    }

    fn index(
        &mut self,
        (file, span): (usize, Span),
        address: &str,
        repeat: Option<Repeat>,
        rest: &[Link<'a>],
    ) -> bool {
        let Some(link) = rest.first() else {
            return false;
        };
        let message = match (&link.step, repeat) {
            (Step::Attribute(name), Some(Repeat::Count)) => format!(
                "`{address}` has `count`, so `{0}` needs an index before it, such as `{address}[0].{0}`",
                name.text
            ),
            (Step::Attribute(name), Some(Repeat::Each)) => format!(
                "`{address}` has `for_each`, so `{0}` needs a key before it, such as `{address}[\"key\"].{0}`",
                name.text
            ),
            (step, Some(Repeat::Once)) if is_extra(step, address.starts_with("module.")) => {
                format!("`{address}` has no `count` or `for_each`, so it takes no index")
            }
            _ => return false,
        };
        let start = if address.starts_with("module.") {
            span.end
        } else {
            span.start
        };
        let span = Span::new(start, link.end);
        self.report.add(UNKNOWN_ATTRIBUTE, file, span, message);
        true
    }

    fn output(&mut self, (file, place): (usize, Span), found: &Reference<'_, 'a>, name: &'a str) {
        let repeat = self.declared.modules.get(name).copied().flatten();
        let rest = found.steps.get(1..).unwrap_or_default();
        let is_known = repeat.filter(|repeat| !found.guarded && *repeat != Repeat::Each);
        if self.index((file, place), &format!("module.{name}"), is_known, rest) {
            return;
        }
        let Some(call) = self.calls.get(name).filter(|_| !found.guarded) else {
            return;
        };
        let mut at = 1;
        match found.steps.get(at).map(|link| &link.step) {
            Some(Step::AttributeSplat | Step::FullSplat) if call.repeat != Repeat::Each => at += 1,
            Some(Step::Index(_) | Step::LegacyIndex(_)) if call.repeat != Repeat::Once => at += 1,
            Some(Step::Attribute(_)) if call.repeat == Repeat::Once => {}
            _ => return,
        }
        let before = found
            .steps
            .get(at - 1)
            .map_or(found.base.end, |link| link.end);
        let (Some((output, end)), Some(known)) =
            (attribute(found.steps, at), self.declared.outputs.get(name))
        else {
            return;
        };
        if known.contains(output) {
            return;
        }
        let near = self.names.near(output, known.iter().copied());
        self.report.add(
            UNKNOWN_ATTRIBUTE,
            file,
            Span::new(before, end),
            format!("the module `{name}` has no output `{output}`{near}"),
        );
    }

    fn attributes(&mut self, file: usize, found: &Reference<'_, 'a>) {
        if found.guarded || found.steps.len() < 2 {
            return;
        }
        let wrong = self.evaluator.wrong_steps(file, found.expr);
        let mut before = found.base.end;
        for link in found.steps {
            let span = Span::new(std::mem::replace(&mut before, link.end), link.end);
            let name = match &link.step {
                Step::Attribute(name) => name.text.to_owned(),
                Step::Index(index) if matches!(index.kind, ExprKind::Template(_)) => {
                    let Some(name) = crate::tflint::module::quoted(index) else {
                        continue;
                    };
                    name
                }
                _ => continue,
            };
            if !wrong.contains(&span) {
                continue;
            }
            let source = self.report.module.files.get(file).map(|file| file.source);
            let shown = source
                .and_then(|source| source.text.get(found.base.start..span.start))
                .unwrap_or("this value");
            self.report.add(
                UNKNOWN_ATTRIBUTE,
                file,
                span,
                format!("`{shown}` has no attribute `{name}`"),
            );
            return;
        }
    }
}
