use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::{Found, Source};
use super::{Import, imports, utf16_order};
use crate::lint::checkstyle::tree::Kind;
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Top,
    Above,
    Inflow,
    Under,
    Bottom,
}

enum Group {
    Any,
    Prefix(String),
    Pattern(Pattern),
}

impl Group {
    fn find(&self, name: &str) -> Option<(usize, usize)> {
        match self {
            Self::Any => Some((0, 0)),
            Self::Prefix(prefix) => name
                .starts_with(prefix.as_str())
                .then_some((0, prefix.len())),
            Self::Pattern(pattern) => pattern.find(name, 0),
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
struct Order {
    place: Place,
    groups: Vec<Group>,
    static_groups: Vec<Group>,
    is_ordered: bool,
    is_separated: bool,
    separates_static: bool,
    sorts_static: bool,
    by_container: bool,
    is_exact: bool,
}

struct Last<'i> {
    import: &'i Import,
    line: u32,
    group: usize,
}

pub(super) fn build(options: &mut Options<'_>) -> Check {
    drop(options.tokens(&[Kind::Import, Kind::StaticImport], &[]));
    let order = Order {
        place: options.choice(
            "option",
            Place::Under,
            &[
                ("top", Place::Top),
                ("above", Place::Above),
                ("inflow", Place::Inflow),
                ("under", Place::Under),
                ("bottom", Place::Bottom),
            ],
        ),
        groups: groups(options, "groups"),
        static_groups: groups(options, "staticGroups"),
        is_ordered: options.flag("ordered", true),
        is_separated: options.flag("separated", false),
        separates_static: options.flag("separatedStaticGroups", false),
        sorts_static: options.flag("sortStaticImportsAlphabetically", false),
        by_container: options.flag("useContainerOrderingForStatic", false),
        is_exact: options.flag("caseSensitive", true),
    };
    Box::new(move |source, found| {
        let imports = imports(source);
        let mut last: Option<Last<'_>> = None;
        for import in imports
            .iter()
            .filter(|import| import.kind != Kind::ModuleImport)
        {
            let group = order.group(import);
            if let Some(last) = &last {
                order.check(source, last, import, group, found);
            }
            last = Some(Last {
                import,
                line: source.file.line(source.end(source.deepest(import.at)) - 1),
                group,
            });
        }
    })
}

fn groups(options: &mut Options<'_>, name: &'static str) -> Vec<Group> {
    let mut groups = Vec::new();
    for word in options.words(name, "") {
        let group = if word == "*" {
            Group::Any
        } else if let Some(pattern) = word.strip_prefix('/') {
            let Some(pattern) = pattern.strip_suffix('/') else {
                options.refuse(name);
                continue;
            };
            Group::Pattern(options.compile(name, pattern))
        } else if word.ends_with('.') {
            Group::Prefix(word)
        } else {
            Group::Prefix(format!("{word}."))
        };
        groups.push(group);
    }
    groups
}

fn is_static(import: &Import) -> bool {
    import.kind == Kind::StaticImport
}

impl Order {
    const fn splits(&self) -> bool {
        matches!(self.place, Place::Top | Place::Bottom)
    }

    fn group(&self, import: &Import) -> usize {
        let groups = if self.splits() && is_static(import) {
            &self.static_groups
        } else {
            &self.groups
        };
        let mut best: Option<(usize, usize, usize)> = None;
        for (index, group) in groups.iter().enumerate() {
            if let Some((start, end)) = group.find(&import.name)
                && best.is_none_or(|(from, length, _)| {
                    start < from || start == from && end - start > length
                })
            {
                best = Some((start, end - start, index));
            }
        }
        best.map_or(groups.len(), |(_, _, index)| index)
    }

    fn check(
        &self,
        source: &Source<'_, '_>,
        last: &Last<'_>,
        import: &Import,
        group: usize,
        found: &mut Found<'_>,
    ) {
        let name = &import.name;
        let crosses = is_static(import) != is_static(last.import);
        let is_split = crosses && self.splits();
        let is_misplaced = crosses
            && match self.place {
                Place::Top | Place::Above => is_static(import),
                Place::Bottom | Place::Under => !is_static(import),
                Place::Inflow => false,
            };
        let same = group.cmp(&last.group);
        let is_block = crosses && (self.splits() || self.separates_static);
        let is_separated = if is_block {
            self.is_separated || self.separates_static
        } else if is_static(import) && self.splits() {
            self.separates_static
        } else {
            self.is_separated
        };
        let has_gap = source.file.line(source.start(import.at)) > last.line + 1;
        if is_separated && (is_block || same != Ordering::Equal) {
            let is_next = if is_split {
                !is_misplaced
            } else {
                same == Ordering::Greater || crosses && same == Ordering::Equal
            };
            if is_next && !has_gap {
                let message = format!("Put a blank line before the import `{name}`");
                found.node(source, import.at, message);
            }
        } else if has_gap {
            let message = format!("Do not separate the import `{name}` from its group");
            found.node(source, import.at, message);
        }
        if is_split || same == Ordering::Equal && crosses && self.place != Place::Inflow {
            if is_misplaced && (is_split || self.is_ordered) {
                let message = format!("The import `{name}` mixes static and other imports");
                found.node(source, import.at, message);
            }
        } else if same == Ordering::Less {
            let message = format!("The import `{name}` belongs to an earlier group");
            found.node(source, import.at, message);
        } else if same == Ordering::Equal && self.is_unsorted(last.import, import) {
            let before = &last.import.name;
            let message = format!("Sort the import `{name}` before `{before}`");
            found.node(source, import.at, message);
        }
    }

    fn is_unsorted(&self, last: &Import, import: &Import) -> bool {
        let is_static = is_static(import);
        if !self.is_ordered
            || is_static && self.splits() && !self.sorts_static && !self.by_container
        {
            return false;
        }
        if is_static && self.by_container {
            let (before, first) = split_name(&last.name);
            let (after, second) = split_name(&import.name);
            let containers = self.compare(before, after);
            return containers.then_with(|| self.compare(first, second)) == Ordering::Greater;
        }
        self.compare(&last.name, &import.name) == Ordering::Greater
    }

    fn compare(&self, a: &str, b: &str) -> Ordering {
        if self.is_exact {
            return utf16_order(a, b);
        }
        let fold = |c: char| {
            let upper = c.to_uppercase().next().unwrap_or(c);
            upper.to_lowercase().next().unwrap_or(upper)
        };
        a.chars().map(fold).cmp(b.chars().map(fold))
    }
}

fn split_name(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or(("", name))
}
