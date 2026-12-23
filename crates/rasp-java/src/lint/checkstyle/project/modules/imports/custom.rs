use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::{Found, Source, is_space};
use super::{Import, imports};
use crate::lint::checkstyle::tree::Kind;
use std::cmp::Reverse;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Group {
    Static,
    SamePackage,
    Standard,
    Special,
    ThirdParty,
    Unassigned,
}

impl Group {
    const fn name(self) -> &'static str {
        match self {
            Self::Static => "STATIC",
            Self::SamePackage => "SAME_PACKAGE",
            Self::Standard => "STANDARD_JAVA_PACKAGE",
            Self::Special => "SPECIAL_IMPORTS",
            Self::ThirdParty => "THIRD_PARTY_PACKAGE",
            Self::Unassigned => "NOT_ASSIGNED",
        }
    }
}

struct Rules {
    order: Vec<Group>,
    depth: usize,
    standard: Pattern,
    special: Pattern,
    third_party: Pattern,
}

struct Line<'a> {
    import: &'a Import,
    group: Group,
    key: Vec<u16>,
    blanks: usize,
}

struct Checker<'a> {
    rules: &'a Rules,
    present: HashSet<Group>,
    separated: bool,
    sorted: bool,
}

struct State<'a> {
    group: Group,
    ordered: &'a Line<'a>,
    accepted_blanks: usize,
}

pub(super) fn build(options: &mut Options<'_>) -> Check {
    options.tokens(&[Kind::Import, Kind::StaticImport, Kind::PackageDef], &[]);
    let (order, depth) = parse_rules(options);
    let rules = Rules {
        order,
        depth,
        standard: options.pattern("standardPackageRegExp", r"^(java|javax)\."),
        special: options.pattern("specialImportsRegExp", "^$"),
        third_party: options.pattern("thirdPartyPackageRegExp", ".*"),
    };
    let separated = options.flag("separateLineBetweenGroups", true);
    let sorted = options.flag("sortImportsInGroupAlphabetically", false);
    Box::new(move |source, found| check(source, found, &rules, separated, sorted))
}

fn parse_rules(options: &mut Options<'_>) -> (Vec<Group>, usize) {
    let text = options.text("customImportOrderRules", "");
    let mut order = Vec::new();
    let mut depth = 0;
    let words = text.split(',').flat_map(|part| part.split("###"));
    for word in words.map(str::trim).filter(|word| !word.is_empty()) {
        let group = match word {
            "STATIC" => Group::Static,
            "STANDARD_JAVA_PACKAGE" => Group::Standard,
            "SPECIAL_IMPORTS" => Group::Special,
            "THIRD_PARTY_PACKAGE" => Group::ThirdParty,
            _ => match same_package_depth(word) {
                Some(given) => {
                    depth = given;
                    Group::SamePackage
                }
                None => {
                    options.refuse("customImportOrderRules");
                    continue;
                }
            },
        };
        order.push(group);
    }
    (order, depth)
}

fn same_package_depth(word: &str) -> Option<usize> {
    let parameter = word.strip_prefix("SAME_PACKAGE")?.trim_start();
    let number = parameter.strip_prefix('(')?.strip_suffix(')')?;
    number.parse().ok().filter(|depth| *depth > 0)
}

fn domain(name: &str, depth: usize) -> String {
    if !name.contains('.') {
        return String::new();
    }
    let parts: Vec<&str> = name.split('.').take(depth).collect();
    parts.join(".")
}

impl Rules {
    fn group(&self, import: &Import, package: &str) -> Group {
        let has = |group| self.order.contains(&group);
        if import.kind == Kind::StaticImport && has(Group::Static) {
            return Group::Static;
        }
        if has(Group::SamePackage) && domain(&import.name, self.depth) == package {
            return Group::SamePackage;
        }
        let best = self
            .order
            .iter()
            .enumerate()
            .filter_map(|(rank, group)| match group {
                Group::Standard => Some((rank, *group, &self.standard)),
                Group::Special => Some((rank, *group, &self.special)),
                _ => None,
            })
            .flat_map(|(rank, group, pattern)| {
                pattern
                    .all(&import.name)
                    .filter(|(start, end)| start < end)
                    .map(move |(start, end)| (end - start, Reverse(start), Reverse(rank), group))
            })
            .max_by_key(|(length, start, rank, _)| (*length, *start, *rank));
        match best {
            Some((_, _, _, group)) => group,
            None if has(Group::ThirdParty) && self.third_party.finds(&import.name) => {
                Group::ThirdParty
            }
            None => Group::Unassigned,
        }
    }
}

fn check(
    source: &Source<'_, '_>,
    found: &mut Found<'_>,
    rules: &Rules,
    separated: bool,
    sorted: bool,
) {
    let root = source.tree.root();
    let package = source
        .child(root, Kind::PackageDef)
        .map(|package| source.join(&source.full_name(package)))
        .map(|name| domain(&name, rules.depth))
        .unwrap_or_default();
    let blank: Vec<u32> = source
        .lines()
        .filter(|(_, text)| text.chars().all(is_space))
        .map(|(line, _)| line)
        .collect();
    let imports = imports(source);
    let mut previous_end = 0;
    let mut lines = Vec::new();
    for import in imports
        .iter()
        .filter(|import| import.kind != Kind::ModuleImport)
    {
        let start = source.line(import.at);
        let before = blank.partition_point(|line| *line <= previous_end);
        let until = blank.partition_point(|line| *line < start);
        previous_end = source.line(source.deep_last(import.at));
        lines.push(Line {
            import,
            group: rules.group(import, &package),
            key: import
                .name
                .encode_utf16()
                .map(|unit| if unit == u16::from(b'.') { 0 } else { unit })
                .collect(),
            blanks: until.saturating_sub(before),
        });
    }
    let checker = Checker {
        rules,
        present: lines.iter().map(|line| line.group).collect(),
        separated,
        sorted,
    };
    let mut rest = lines.iter();
    let Some(first) = rest.next() else {
        return;
    };
    let mut state = State {
        group: first.group,
        ordered: first,
        accepted_blanks: 0,
    };
    for line in rest {
        checker.step(source, found, &mut state, line);
    }
}

impl Checker<'_> {
    fn following(&self, group: Group) -> Option<Group> {
        let at = self.rules.order.iter().rposition(|rule| *rule == group)?;
        let mut later = self.rules.order.iter().skip(at + 1);
        later.find(|rule| self.present.contains(rule)).copied()
    }

    fn step<'a>(
        &self,
        source: &Source<'_, '_>,
        found: &mut Found<'_>,
        state: &mut State<'a>,
        line: &'a Line<'a>,
    ) {
        let at = line.import.at;
        let name = &line.import.name;
        let following = self.following(state.group);
        state.accepted_blanks += line.blanks;
        if line.group == state.group {
            let blanks = if line.group == Group::Unassigned {
                state.accepted_blanks
            } else {
                line.blanks
            };
            if blanks > 0 {
                let message = format!("Extra separation in import group before '{name}'");
                found.node(source, at, message);
            }
            state.accepted_blanks = 0;
            if self.sorted && line.key < state.ordered.key {
                let other = &state.ordered.import.name;
                let message = format!(
                    "Wrong lexicographical order for '{name}' import. Should be before '{other}'."
                );
                found.node(source, at, message);
            } else {
                state.ordered = line;
            }
            return;
        }
        let is_next = following == Some(line.group);
        if !is_next && line.group == Group::Unassigned && following.is_some() {
            let message =
                format!("Imports without groups should be placed at the end of the import list: '{name}'.");
            found.node(source, at, message);
        } else if is_next || line.group == Group::Unassigned {
            if self.separated && line.blanks != 1 {
                let message =
                    format!("'{name}' should be separated from previous import group by one line.");
                found.node(source, at, message);
            }
            *state = State {
                group: line.group,
                ordered: line,
                accepted_blanks: 0,
            };
        } else {
            let group = line.group.name();
            let expected = following.map_or_else(
                || "not assigned imports".to_owned(),
                |next| format!("group '{}'", next.name()),
            );
            let message = format!(
                "Import statement for '{name}' is in the wrong order. Should be in the '{group}' \
                 group, expecting {expected} on this line."
            );
            found.node(source, at, message);
        }
    }
}
