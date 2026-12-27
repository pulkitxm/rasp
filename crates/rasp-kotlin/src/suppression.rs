use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use crate::config::{Config, Defaults};
use crate::kept_directives::{KeptDirectives, TAGS};
use crate::kind::{
    ANNOTATION_ENTRY, CONSTRUCTOR_CALLEE, KT_ANNOTATED, RBRACE, TYPE_REFERENCE, VALUE_ARGUMENT,
};
use crate::tree::{Node, Tree};

const MAPPED: &[(&str, &[&str])] = &[
    ("EnumEntryName", &["standard:enum-entry-name-case"]),
    (
        "RemoveCurlyBracesFromTemplate",
        &["standard:string-template"],
    ),
    ("ClassName", &["standard:class-naming"]),
    ("FunctionName", &["standard:function-naming"]),
    ("LocalVariableName", &["standard:backing-property-naming"]),
    ("PackageName", &["standard:package-name"]),
    (
        "PropertyName",
        &[
            "standard:property-naming",
            "standard:backing-property-naming",
        ],
    ),
    ("ConstPropertyName", &["standard:property-naming"]),
    (
        "ObjectPropertyName",
        &[
            "standard:property-naming",
            "standard:backing-property-naming",
        ],
    ),
    ("PrivatePropertyName", &["standard:property-naming"]),
    ("UnusedImport", &["standard:no-unused-imports"]),
];

#[cfg(test)]
thread_local! {
    pub static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub type Rules = Rc<BTreeSet<String>>;

pub fn applies(rules: &Rules, rule: &str) -> bool {
    rules.is_empty() || rules.contains(rule)
}

#[derive(Debug, Clone)]
struct Comment {
    rules: Rules,
    start: bool,
}

#[derive(Debug)]
struct Range {
    first: usize,
    last: usize,
    rules: Rules,
}

#[derive(Debug, Default)]
struct Current {
    node: Option<Node>,
    rules: Vec<Rules>,
    kept: Vec<Rules>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Free,
    Kept,
    Suppressed,
}

#[derive(Debug)]
pub struct Suppressions {
    tags: Option<(String, String)>,
    version: Option<u64>,
    scanned: usize,
    relevant: bool,
    annotated: HashMap<Node, BTreeMap<Node, Rules>>,
    sorted: Vec<Node>,
    owners: HashMap<Node, Node>,
    comments: HashMap<Node, Comment>,
    ranges: Vec<Range>,
    kept: Option<KeptDirectives>,
    current: Current,
    updates: u64,
}

impl Suppressions {
    pub fn new(config: &Config) -> Self {
        let tag = |name: &str, default: &str| config.property(name).unwrap_or(default).to_owned();
        let tags = config
            .boolean("ij_formatter_tags_enabled", Defaults::all(false))
            .then(|| {
                (
                    tag("ij_formatter_off_tag", "@formatter:off"),
                    tag("ij_formatter_on_tag", "@formatter:on"),
                )
            });
        Self {
            tags,
            version: None,
            scanned: 0,
            relevant: false,
            annotated: HashMap::new(),
            sorted: Vec::new(),
            owners: HashMap::new(),
            comments: HashMap::new(),
            ranges: Vec::new(),
            kept: config.careful.then(KeptDirectives::default),
            current: Current::default(),
            updates: 0,
        }
    }

    pub const fn updates(&self) -> u64 {
        self.updates
    }

    pub fn names(&self, rule: &str) -> bool {
        let annotated = self.annotated.values().flat_map(BTreeMap::values);
        let ranges = self.ranges.iter().map(|range| &range.rules);
        annotated.chain(ranges).any(|rules| applies(rules, rule))
            || self.kept.as_ref().is_some_and(|kept| kept.names(rule))
    }

    #[inline]
    pub fn any(&mut self, tree: &mut Tree) -> bool {
        if self.version != Some(tree.version()) {
            self.refresh(tree);
        }
        !self.annotated.is_empty()
            || !self.ranges.is_empty()
            || self.kept.as_ref().is_some_and(|kept| !kept.is_empty())
    }

    #[inline(never)]
    fn refresh(&mut self, tree: &mut Tree) {
        self.version = Some(tree.version());
        self.current.node = None;
        if !self.relevant {
            self.relevant = self.tags.is_some()
                || tree.buffer_contains("Suppress", self.scanned)
                || (self.kept.is_some() && tree.buffer_contains("ktlint-disable", self.scanned));
            self.scanned = tree.buffer_len();
            if !self.relevant {
                return;
            }
            let tags = self.tags.iter();
            let directives = self.kept.iter().flat_map(|_| TAGS.map(str::to_owned));
            tree.watch(
                tags.flat_map(|(off, on)| [off.clone(), on.clone()])
                    .chain(directives)
                    .collect(),
            );
        }
        let touched = tree.take_touched();
        if !touched.is_empty() || !self.comments.is_empty() {
            self.updates += 1;
        }
        for node in touched {
            self.update(tree, node);
        }
        if !self.comments.is_empty() {
            self.ranges = ranges(tree, &self.comments);
        }
        if let Some(kept) = &mut self.kept {
            kept.refresh(tree);
        }
    }

    fn update(&mut self, tree: &Tree, node: Node) {
        if let Some(owner) = self.owners.remove(&node)
            && let Some(entries) = self.annotated.get_mut(&owner)
        {
            _ = entries.remove(&node);
            if entries.is_empty() {
                _ = self.annotated.remove(&owner);
                if let Ok(at) = self.sorted.binary_search(&owner) {
                    _ = self.sorted.remove(at);
                }
            }
        }
        _ = self.comments.remove(&node);
        if self.comments.is_empty() {
            self.ranges.clear();
        }
        if !tree.is_attached(node) {
            if let Some(kept) = &mut self.kept {
                kept.update(tree, node);
            }
            return;
        }
        if tree.kind(node) != ANNOTATION_ENTRY {
            if let Some(comment) = self.comment(tree, node) {
                _ = self.comments.insert(node, comment);
            } else if let Some(kept) = &mut self.kept {
                kept.update(tree, node);
            }
        } else if is_suppress(tree, node)
            && let Some((owner, rules)) = annotation(tree, node)
        {
            _ = self.owners.insert(node, owner);
            _ = self.annotated.entry(owner).or_default().insert(node, rules);
            if let Err(at) = self.sorted.binary_search(&owner) {
                self.sorted.insert(at, owner);
            }
        }
    }

    #[inline(never)]
    pub fn verdict(&mut self, tree: &Tree, node: Node, rule: &str) -> Verdict {
        if self.current.node != Some(node) {
            let kept = self.kept.as_ref();
            self.current = Current {
                node: Some(node),
                rules: self.rules_at(tree, node),
                kept: kept.map_or_default(|kept| kept.rules_at(tree, node)),
            };
        }
        let names = |rules: &Vec<Rules>| rules.iter().any(|rules| applies(rules, rule));
        if names(&self.current.rules) {
            Verdict::Suppressed
        } else if names(&self.current.kept) {
            Verdict::Kept
        } else {
            Verdict::Free
        }
    }

    fn rules_at(&self, tree: &Tree, node: Node) -> Vec<Rules> {
        #[cfg(test)]
        LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
        let mut found = Vec::new();
        if !self.annotated.is_empty() {
            let after = tree
                .first_non_empty_leaf(node)
                .or_else(|| tree.next_leaf(node));
            let before = tree.prev_leaf(after.unwrap_or(node));
            for leaf in [after, before].into_iter().flatten() {
                for owner in std::iter::once(leaf).chain(tree.parents(leaf)) {
                    if self.sorted.binary_search(&owner).is_ok()
                        && let Some(entries) = self.annotated.get(&owner)
                    {
                        found.extend(entries.values().map(Rc::clone));
                    }
                }
            }
        }
        if !self.ranges.is_empty() {
            let offset = tree.start(node);
            let covering = |range: &&Range| (range.first..=range.last).contains(&offset);
            found.extend(
                self.ranges
                    .iter()
                    .filter(covering)
                    .map(|range| Rc::clone(&range.rules)),
            );
        }
        found
    }

    fn comment(&self, tree: &Tree, node: Node) -> Option<Comment> {
        let (off, on) = self.tags.as_ref()?;
        let text = tree.text(node);
        let text = text.strip_prefix("//").unwrap_or(&text);
        let text = text.strip_prefix("/*").unwrap_or(text);
        let text = text.strip_suffix("*/").unwrap_or(text).trim();
        let mut parts = text.split(' ');
        let first = parts.next()?;
        let start = first == off;
        (start || first == on).then(|| Comment {
            rules: Rc::new(parts.map(str::to_owned).collect()),
            start,
        })
    }
}

fn ranges(tree: &Tree, comments: &HashMap<Node, Comment>) -> Vec<Range> {
    let mut comments: Vec<(usize, Node, &Comment)> = comments
        .iter()
        .map(|(node, comment)| (tree.start(*node), *node, comment))
        .collect();
    comments.sort_by_key(|(start, ..)| *start);
    let mut ranges = Vec::new();
    let mut open: Vec<(usize, Node, &Comment)> = Vec::new();
    for (offset, node, comment) in comments {
        if comment.start {
            open.push((offset, node, comment));
        } else if let Some(at) = open
            .iter()
            .rposition(|(.., start)| start.rules == comment.rules)
        {
            let (first, ..) = open.remove(at);
            ranges.extend(offset.checked_sub(1).map(|last| Range {
                first,
                last,
                rules: Rc::clone(&comment.rules),
            }));
        }
    }
    for (first, node, comment) in open {
        let brace = tree
            .parent(node)
            .and_then(|parent| tree.last(parent))
            .filter(|last| tree.kind(*last) == RBRACE);
        let last = brace.map_or_else(
            || Some(tree.end(tree.next(node).unwrap_or(node))),
            |brace| tree.start(brace).checked_sub(1),
        );
        ranges.extend(last.map(|last| Range {
            first,
            last,
            rules: Rc::clone(&comment.rules),
        }));
    }
    ranges
}

fn is_suppress(tree: &Tree, node: Node) -> bool {
    tree.find_child(node, CONSTRUCTOR_CALLEE)
        .and_then(|callee| tree.find_child(callee, TYPE_REFERENCE))
        .is_some_and(|reference| {
            matches!(
                tree.text(reference).as_ref(),
                "Suppress" | "SuppressWarnings"
            )
        })
}

fn annotation(tree: &Tree, node: Node) -> Option<(Node, Rules)> {
    let mut all = false;
    let mut rules = BTreeSet::new();
    for argument in tree
        .descendants(node)
        .filter(|child| tree.kind(*child) == VALUE_ARGUMENT)
    {
        let text = tree.text(argument);
        let id = text
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'))
            .unwrap_or(&text);
        if id == "ktlint" || id == "ktlint:ktlint:suppress-all-rules" {
            all = true;
        } else if let Some(rule) = id.strip_prefix("ktlint:") {
            rules.insert(rule.to_owned());
        } else if let Some((_, mapped)) = MAPPED.iter().find(|(name, _)| *name == id) {
            rules.extend(mapped.iter().map(|rule| (*rule).to_owned()));
        }
    }
    if !all && rules.is_empty() {
        return None;
    }
    let annotated = tree
        .parents(node)
        .find(|parent| KT_ANNOTATED.contains(tree.kind(*parent)))?;
    Some((
        annotated,
        Rc::new(if all { BTreeSet::new() } else { rules }),
    ))
}
