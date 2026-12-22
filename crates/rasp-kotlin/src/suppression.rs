use std::collections::BTreeSet;

use crate::config::{Config, Defaults};
use crate::kind::{
    ANNOTATION_ENTRY, COMMENTS, CONSTRUCTOR_CALLEE, KT_ANNOTATED, RBRACE, TYPE_REFERENCE,
    VALUE_ARGUMENT,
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

#[derive(Debug)]
struct Hint {
    first: usize,
    last: Option<usize>,
    rules: BTreeSet<String>,
}

#[derive(Debug)]
struct Comment {
    node: Node,
    rules: BTreeSet<String>,
    start: bool,
}

#[derive(Debug)]
pub struct Suppressions {
    tags: Option<(String, String)>,
    version: Option<u64>,
    scanned: usize,
    relevant: bool,
    hints: Vec<Hint>,
}

impl Suppressions {
    pub fn new(config: &Config) -> Self {
        let tag = |name: &str, default: &str| config.property(name).unwrap_or(default).to_owned();
        let tags = config
            .boolean("ij_formatter_tags_enabled", &Defaults::all(false))
            .then(|| {
                (
                    tag("ij_formatter_off_tag", "@formatter:off"),
                    tag("ij_formatter_on_tag", "@formatter:on"),
                )
            });
        Self {
            relevant: tags.is_some(),
            tags,
            version: None,
            scanned: 0,
            hints: Vec::new(),
        }
    }

    #[inline]
    pub fn any(&mut self, tree: &Tree) -> bool {
        if self.version != Some(tree.version()) {
            self.refresh(tree);
        }
        !self.hints.is_empty()
    }

    fn refresh(&mut self, tree: &Tree) {
        self.version = Some(tree.version());
        if !self.relevant {
            self.relevant = tree.buffer_contains("Suppress", self.scanned);
            self.scanned = tree.buffer_len();
        }
        if self.relevant {
            self.hints = self.find(tree);
        }
    }

    pub fn suppress(&self, tree: &Tree, node: Node, rule: &str) -> bool {
        let offset = tree.start(node);
        self.hints.iter().any(|hint| {
            offset >= hint.first
                && hint.last.is_some_and(|last| offset <= last)
                && (hint.rules.is_empty() || hint.rules.contains(rule))
        })
    }

    fn find(&self, tree: &Tree) -> Vec<Hint> {
        let mut hints = Vec::new();
        let mut comments = Vec::new();
        for node in tree.descendants(tree.root()) {
            let kind = tree.kind(node);
            if COMMENTS.contains(kind) {
                comments.extend(self.comment(tree, node));
            } else if kind == ANNOTATION_ENTRY && is_suppress(tree, node) {
                hints.extend(annotation(tree, node));
            }
        }
        hints.extend(pair(tree, comments));
        hints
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
            node,
            rules: parts.map(str::to_owned).collect(),
            start,
        })
    }
}

fn pair(tree: &Tree, comments: Vec<Comment>) -> Vec<Hint> {
    let mut hints = Vec::new();
    let mut open: Vec<Comment> = Vec::new();
    for comment in comments {
        if comment.start {
            open.push(comment);
        } else if let Some(at) = open.iter().rposition(|start| start.rules == comment.rules) {
            let start = open.remove(at);
            hints.push(Hint {
                first: tree.start(start.node),
                last: tree.start(comment.node).checked_sub(1),
                rules: comment.rules,
            });
        }
    }
    for comment in open {
        let brace = tree
            .parent(comment.node)
            .and_then(|parent| tree.last(parent))
            .filter(|last| tree.kind(*last) == RBRACE);
        let last = brace.map_or_else(
            || Some(tree.end(tree.next(comment.node).unwrap_or(comment.node))),
            |brace| tree.start(brace).checked_sub(1),
        );
        hints.push(Hint {
            first: tree.start(comment.node),
            last,
            rules: comment.rules,
        });
    }
    hints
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

fn annotation(tree: &Tree, node: Node) -> Option<Hint> {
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
    Some(Hint {
        first: tree.start(annotated),
        last: Some(tree.end(annotated)),
        rules: if all { BTreeSet::new() } else { rules },
    })
}
