use std::path::{Path, PathBuf};

use super::edit::Edit;
use super::plan::{Cure, Fix, Kept, Plan, Planned, needs_unsafe};
use super::remedies::Kind;
use super::site::Site;
use super::sources::Place;
use crate::audit::discover::relative;
use crate::diagnostic::LineIndex;

const CONFIGS: [&str; 6] = [
    "vite.config",
    "astro.config",
    "svelte.config",
    "next.config",
    "webpack.config",
    "webpack.prod",
];

const MINIFIED: &str = "it changes how every file of the build is written";

type Switches = Vec<(String, std::ops::Range<usize>)>;

const NAMES: [&str; 4] = ["minify", "cssMinify", "swcMinify", "minimize"];

#[cfg(feature = "js")]
fn switched_off(path: &str, text: &str) -> Option<Switches> {
    use oxc_ast::ast::{
        AssignmentExpression, ConditionalExpression, Expression, IfStatement, LogicalExpression,
        MemberExpression, ObjectProperty, SwitchStatement,
    };
    use oxc_ast_visit::{Visit, walk};
    use oxc_span::Span;

    const KNOWN: [&[&str]; 6] = [
        &["build", "minify"],
        &["build", "cssMinify"],
        &["vite", "build", "minify"],
        &["vite", "build", "cssMinify"],
        &["optimization", "minimize"],
        &["swcMinify"],
    ];

    #[derive(Default)]
    struct Off {
        found: Switches,
        path: Vec<String>,
        depth: usize,
        lost: bool,
    }

    impl Off {
        fn note(&mut self, place: &[String], value: &Expression<'_>) {
            if let (Some(name), Expression::BooleanLiteral(literal)) = (place.last(), value)
                && !literal.value
                && KNOWN.contains(
                    &place
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .as_slice(),
                )
            {
                let Span { start, end, .. } = literal.span;
                self.found
                    .push((name.clone(), start as usize..end as usize));
            }
        }
    }

    fn member(expression: &MemberExpression<'_>) -> Vec<String> {
        let name = expression
            .static_property_name()
            .and_then(|name| Some(name.as_str()?.to_owned()));
        let mut path = expression
            .object()
            .as_member_expression()
            .map_or_else(Vec::new, member);
        path.push(name.unwrap_or_default());
        path
    }

    impl<'a> Visit<'a> for Off {
        fn visit_expression(&mut self, expression: &Expression<'a>) {
            if self.depth >= super::jsx::DEEPEST {
                self.lost = true;
                return;
            }
            self.depth += 1;
            walk::walk_expression(self, expression);
            self.depth -= 1;
        }

        fn visit_object_property(&mut self, property: &ObjectProperty<'a>) {
            let name = property
                .key
                .static_name()
                .and_then(|name| Some(name.as_str()?.to_owned()));
            self.path.push(name.unwrap_or_default());
            let place = self.path.clone();
            self.note(&place, &property.value);
            walk::walk_object_property(self, property);
            drop(self.path.pop());
        }

        fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
            if let Some(target) = assignment.left.as_member_expression() {
                self.note(&member(target), &assignment.right);
            }
            walk::walk_assignment_expression(self, assignment);
        }

        fn visit_if_statement(&mut self, _: &IfStatement<'a>) {}

        fn visit_switch_statement(&mut self, _: &SwitchStatement<'a>) {}

        fn visit_conditional_expression(&mut self, _: &ConditionalExpression<'a>) {}

        fn visit_logical_expression(&mut self, _: &LogicalExpression<'a>) {}
    }

    super::jsx::with_program(path, text, |program| {
        let mut off = Off::default();
        off.visit_program(program);
        (!off.lost).then_some(off.found)
    })
    .flatten()
}

#[cfg(not(feature = "js"))]
const fn switched_off(_: &str, _: &str) -> Option<Switches> {
    None
}

fn configs(site: &Site, root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for home in &site.homes {
        for dir in home
            .folder
            .dir
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(root))
        {
            for name in CONFIGS {
                for extension in ["js", "mjs", "cjs", "ts", "mts"] {
                    let path = dir.join(format!("{name}.{extension}"));
                    if path.is_file() && !found.contains(&path) {
                        found.push(path);
                    }
                }
            }
        }
    }
    found
}

fn leave(plan: &mut Plan, reason: &str) {
    plan.kept.push(Kept {
        fix: "minify",
        page: None,
        about: None,
        reason: reason.to_owned(),
        places: Vec::<Place>::new(),
    });
}

pub(crate) fn turn_on(
    site: &Site,
    root: &Path,
    (narrowed, allow_unsafe): (bool, bool),
    plan: &mut Plan,
) {
    if cfg!(not(feature = "js")) {
        leave(plan, "this build of rasp cannot read build configs");
        return;
    }
    if narrowed {
        leave(
            plan,
            "it changes every page, and only some pages are chosen",
        );
        return;
    }
    if !site.pinned().is_empty() {
        leave(
            plan,
            "a page pins a file by its hash, which minifying would change",
        );
        return;
    }
    let mut any = false;
    for path in configs(site, root) {
        let shown = relative(&path, root);
        let Some(text) = rasp_write::read_disk(&path)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
        else {
            any = true;
            leave(plan, &format!("rasp cannot read {shown}"));
            continue;
        };
        let Some(switches) = switched_off(&shown, &text) else {
            any = true;
            leave(plan, &format!("rasp cannot parse {shown}"));
            continue;
        };
        if switches.is_empty() && NAMES.iter().any(|name| text.contains(name)) {
            any = true;
            leave(
                plan,
                &format!("{shown} decides about minifying in a way that rasp does not change"),
            );
        }
        let names: std::collections::BTreeSet<&String> =
            switches.iter().map(|(name, _)| name).collect();
        if names.len() < switches.len() {
            any = true;
            leave(
                plan,
                &format!("{shown} turns minifying off for more than one build"),
            );
            continue;
        }
        for (name, span) in switches {
            any = true;
            if !allow_unsafe {
                leave(plan, &needs_unsafe(MINIFIED));
                continue;
            }
            plan.fixes.push(Planned {
                fix: Fix {
                    rule: "minify",
                    kind: Kind::Unsafe,
                    file: shown.clone(),
                    line: LineIndex::new(&text).line_of(span.start) + 1,
                    message: format!("set {name} to true"),
                    pages: 0,
                },
                path: path.clone(),
                edits: vec![Edit {
                    span,
                    text: "true".to_owned(),
                }],
                covers: std::collections::BTreeSet::new(),
                cure: Cure::Config,
                group: false,
                why: MINIFIED,
                swap: None,
            });
        }
        drop(plan.texts.insert(path, text));
    }
    if !any {
        leave(plan, "no build config turns minifying off");
    }
}

#[cfg(all(test, feature = "js"))]
mod tests {
    use super::switched_off;

    #[test]
    fn only_a_literal_false_is_found() {
        let found = |text: &str| {
            switched_off("vite.config.ts", text)
                .unwrap()
                .into_iter()
                .map(|(name, span)| format!("{name}={}", text.get(span).unwrap_or_default()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found("export default { build: { minify: false, 'cssMinify': false } }"),
            ["minify=false", "cssMinify=false"]
        );
        assert_eq!(
            found(
                "module.exports = { webpack: (c) => { c.optimization.minimize = false; return c } }"
            ),
            ["minimize=false"]
        );
        assert!(
            found("export default { minify: debug, x: false, y: { minify: true } }").is_empty(),
            "computed or on"
        );
        assert!(
            found("export default { plugins: [banner({ minify: false })], minify: false }")
                .is_empty(),
            "an option of a plugin"
        );
        assert_eq!(
            found("export default defineConfig({ vite: { build: { minify: false } } })"),
            ["minify=false"]
        );
        assert_eq!(
            switched_off("vite.config.ts", "export default { minify: false"),
            None,
            "broken"
        );
        assert!(
            found(
                "export default ({ mode }) => mode === 'dev' ? { build: { minify: false } } : {}"
            )
            .is_empty(),
            "only for some builds"
        );
    }
}
