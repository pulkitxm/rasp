use std::cell::OnceCell;

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::outline::Spans;
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["open"],
    autocorrect: true,
    make: |_| Box::new(FileWrite::default()),
    ..CopDef::new("Style/FileWrite")
};

#[derive(Default)]
struct FileWrite<'a> {
    places: OnceCell<Places<'a>>,
}

struct Places<'a> {
    heredocs: Vec<Node<'a>>,
    writings: Vec<Writing<'a>>,
    literals: Spans<bool>,
}

impl<'a> Places<'a> {
    fn of(cx: &Cx<'a>) -> Self {
        let mut heredocs: Vec<_> = cx.root.into_iter().flat_map(heredocs).collect();
        heredocs.sort_by_key(|heredoc| heredoc_range(*heredoc).begin_pos());
        let nodes = cx.root.into_iter().flat_map(Node::each_node);
        let mut writings: Vec<_> = nodes
            .filter(|node| node.is(Kind::Send) && node.is_method("open"))
            .filter_map(writing)
            .collect();
        writings.sort_by_key(|writing| writing.range.begin_pos());
        let mut literals = Spans::new();
        if let Some(root) = cx.root {
            add_literals(root, None, &mut literals);
        }
        literals.sort();
        Self {
            heredocs,
            writings,
            literals,
        }
    }
}

crate::patterns! {
    OPEN = r#"(send
      (const {nil? cbase} :File)
      :open
      $_
      (str ${"w" "wt" "wb" "w+" "w+t" "w+b"})
      (block-pass (sym :write))?)"#;
    WRITE = r"{
        (send _ :write $_)
        (block _ (args (arg _name)) (send (lvar _name) :write $_))
        (numblock _ 1 (send (lvar :_1) :write $_))
        (itblock _ :it (send (lvar :it) :write $_))
    }";
}

struct Writing<'a> {
    filename: Node<'a>,
    is_binary: bool,
    content: Node<'a>,
    node: Node<'a>,
    range: Range<'a>,
}

fn writing<'a>(open: Node<'a>) -> Option<Writing<'a>> {
    let found = OPEN.captures(open)?;
    let node = open.parent()?;
    let content = WRITE.captures(node)?.first()?.node()?;
    (!content.is(Kind::Splat)).then_some(Writing {
        filename: found.first()?.node()?,
        is_binary: found.get(1)?.child().str()?.ends_with('b'),
        content,
        node,
        range: open.loc_selector()?.with_end(node.end_pos()),
    })
}

fn heredocs<'a>(node: Node<'a>) -> impl Iterator<Item = Node<'a>> {
    std::iter::once(node)
        .chain(node.descendants().filter(|child| child.is_any_str()))
        .filter(|child| child.is_heredoc())
}

fn heredoc_range<'a>(heredoc: Node<'a>) -> Range<'a> {
    let (body, end) = (
        heredoc.loc(LocKey::HeredocBody),
        heredoc.loc(LocKey::HeredocEnd),
    );
    body.zip(end).map_or_else(
        || heredoc.range(),
        |(body, end)| body.with_end(end.end_pos()),
    )
}

fn rest_of_line(range: Range<'_>) -> Range<'_> {
    range.end().with_end(range.src.line_end(range.last_line()))
}

fn is_literal(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Array => node.is_percent_literal(),
        kind => kind.is_any_str() || kind.is_any_sym() || kind == Kind::Regexp,
    }
}

fn add_literals(node: Node<'_>, outer: Option<usize>, literals: &mut Spans<bool>) {
    let own = node.expr().map(|expr| {
        let span = (expr.begin_pos(), expr.end_pos());
        literals.add(is_literal(node), span, outer)
    });
    for child in node.child_nodes() {
        add_literals(child, own.or(outer), literals);
    }
}

fn is_line_end_inside_literal(places: &Places<'_>, rest: Range<'_>) -> bool {
    let at = rest.end_pos();
    let innermost = places
        .literals
        .innermost(at, |begin, end| begin < at && at < end);
    innermost.unwrap_or_default()
}

impl<'a> Writing<'a> {
    fn method(&self) -> &'static str {
        if self.is_binary { "binwrite" } else { "write" }
    }

    fn removed_heredocs(&self) -> Vec<Node<'a>> {
        let mut removed: Vec<_> = heredocs(self.filename)
            .chain(heredocs(self.content))
            .filter(|heredoc| heredoc_range(*heredoc).end_pos() <= self.node.end_pos())
            .collect();
        removed.sort_by_key(|heredoc| heredoc_range(*heredoc).begin_pos());
        removed
    }

    fn contains_foreign_heredoc(&self, places: &Places<'a>, removed: &[Node<'a>]) -> bool {
        let begin_of = |heredoc: &Node<'a>| heredoc_range(*heredoc).begin_pos();
        let first = places
            .heredocs
            .partition_point(|heredoc| begin_of(heredoc) < self.range.begin_pos());
        places.heredocs[first..]
            .iter()
            .take_while(|heredoc| begin_of(heredoc) <= self.range.end_pos())
            .any(|heredoc| {
                !removed.iter().any(|other| other.same(*heredoc))
                    && self.range.contains(heredoc_range(*heredoc))
            })
    }

    fn bodies_to_restore(&self, removed: &[Node<'a>]) -> Vec<Range<'a>> {
        let bodies: Vec<_> = removed
            .iter()
            .map(|heredoc| heredoc_range(*heredoc))
            .collect();
        let arguments = [self.filename.range(), self.content.range()];
        let is_inside = |body: Range<'a>| {
            arguments
                .iter()
                .chain(&bodies)
                .any(|container| *container != body && container.contains(body))
        };
        bodies
            .iter()
            .copied()
            .filter(|body| !is_inside(*body))
            .collect()
    }

    fn overlaps_later_replacement(&self, places: &Places<'a>, corrected: Range<'a>) -> bool {
        let first = places
            .writings
            .partition_point(|other| other.range.begin_pos() <= corrected.begin_pos());
        places.writings[first..]
            .iter()
            .take_while(|other| other.range.begin_pos() < corrected.end_pos())
            .any(|other| !other.node.same(self.node))
    }

    fn correct(&self, places: &Places<'a>, fix: &mut Corrector<'a>) {
        let removed = self.removed_heredocs();
        if self.contains_foreign_heredoc(places, &removed) {
            return;
        }
        let bodies = self.bodies_to_restore(&removed);
        let mut range = self.range;
        let mut replacement = format!(
            "{}({}, {})",
            self.method(),
            self.filename.source(),
            self.content.source()
        );
        if !bodies.is_empty() {
            let rest = rest_of_line(range);
            if is_line_end_inside_literal(places, rest) {
                return;
            }
            range = range.join(rest);
            replacement.push_str(rest.source());
            for body in bodies {
                replacement.push('\n');
                replacement.push_str(body.source());
            }
        }
        if !self.overlaps_later_replacement(places, range) {
            fix.replace(range, replacement);
        }
    }
}

impl<'a> Cop<'a> for FileWrite<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(writing) = writing(node) {
            let message = format!("Use `File.{}`.", writing.method());
            cx.add(writing.node, message, |fix| {
                let places = self.places.get_or_init(|| Places::of(cx));
                writing.correct(places, fix);
            });
        }
    }
}
